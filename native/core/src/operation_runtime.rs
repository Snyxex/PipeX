//! Operation admission and lifetime accounting. One manager per engine.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Configuration,
    Capacity,
    IdExhausted,
    Aborted,
    Timeout,
    Finished,
}

struct State {
    active: usize,
    next_id: u64,
}

struct ManagerInner {
    max_active: usize,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct Manager {
    inner: Arc<ManagerInner>,
}

impl Manager {
    pub fn new(max_active: usize) -> Result<Self, Error> {
        if max_active == 0 {
            return Err(Error::Configuration);
        }
        Ok(Self {
            inner: Arc::new(ManagerInner {
                max_active,
                state: Mutex::new(State {
                    active: 0,
                    next_id: 1,
                }),
            }),
        })
    }

    pub fn active(&self) -> usize {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active
    }

    pub fn start(&self, timeout_ms: u64) -> Result<Operation, Error> {
        if timeout_ms > 0x7fff_ffff {
            return Err(Error::Configuration);
        }
        let deadline = if timeout_ms == 0 {
            None
        } else {
            Some(
                Instant::now()
                    .checked_add(Duration::from_millis(timeout_ms))
                    .ok_or(Error::Configuration)?,
            )
        };
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.active >= self.inner.max_active {
            return Err(Error::Capacity);
        }
        let id = state.next_id;
        state.next_id = id.checked_add(1).ok_or(Error::IdExhausted)?;
        state.active += 1;
        Ok(Operation {
            lease: Some(Arc::new(Lease {
                manager: self.inner.clone(),
                token: Token {
                    cancelled: Arc::new(AtomicBool::new(false)),
                    deadline,
                },
                id,
            })),
        })
    }
}

/// A cancellation token does not itself retain operation capacity.
#[derive(Clone)]
pub struct Token {
    cancelled: Arc<AtomicBool>,
    deadline: Option<Instant>,
}

impl Token {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn check(&self) -> Result<(), Error> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Error::Aborted);
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(Error::Timeout);
        }
        Ok(())
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }
}

struct Lease {
    manager: Arc<ManagerInner>,
    token: Token,
    id: u64,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let mut state = self.manager.state.lock().unwrap_or_else(|e| e.into_inner());
        state.active -= 1;
    }
}

pub struct Operation {
    lease: Option<Arc<Lease>>,
}

impl Operation {
    pub fn id(&self) -> Result<u64, Error> {
        Ok(self.lease.as_ref().ok_or(Error::Finished)?.id)
    }

    pub fn token(&self) -> Result<Token, Error> {
        Ok(self.lease.as_ref().ok_or(Error::Finished)?.token.clone())
    }

    /// Obtain before handing work to another executor. Hold until the work
    /// actually settles, even if the caller has already stopped waiting.
    pub fn track(&self) -> Result<Work, Error> {
        let lease = self.lease.as_ref().ok_or(Error::Finished)?;
        lease.token.check()?;
        Ok(Work {
            lease: lease.clone(),
        })
    }

    /// End the caller-visible operation without releasing outstanding work.
    pub fn finish(&mut self) {
        self.lease = None;
    }
}

pub struct Work {
    lease: Arc<Lease>,
}

impl Work {
    pub fn token(&self) -> &Token {
        &self.lease.token
    }

    pub fn id(&self) -> u64 {
        self.lease.id
    }
}
