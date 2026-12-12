//! Bounded admission and scheduling state for trusted native jobs.
//! The executor owns synchronization, threads, deadlines and job results.
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Configuration,
    Closed,
    QueueFull,
    Allocation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Draining,
    Closed,
}

pub struct Scheduler<T> {
    pending: VecDeque<T>,
    max_threads: usize,
    capacity: usize,
    active: usize,
    state: State,
}

impl<T> Scheduler<T> {
    pub fn new(max_threads: usize, max_queue: usize) -> Result<Self, Error> {
        if !(1..=128).contains(&max_threads) || !(1..=100_000).contains(&max_queue) {
            return Err(Error::Configuration);
        }
        Ok(Self {
            pending: VecDeque::new(),
            max_threads,
            capacity: max_threads + max_queue,
            active: 0,
            state: State::Open,
        })
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn counts(&self) -> (usize, usize) {
        (self.active, self.pending.len())
    }

    /// Retain ownership of rejected jobs at the caller, including allocation failure.
    pub fn submit(&mut self, job: T) -> Result<(), (Error, T)> {
        if self.state != State::Open {
            return Err((Error::Closed, job));
        }
        if self.active + self.pending.len() >= self.capacity {
            return Err((Error::QueueFull, job));
        }
        if self.pending.try_reserve(1).is_err() {
            return Err((Error::Allocation, job));
        }
        self.pending.push_back(job);
        Ok(())
    }

    /// Reserve one execution slot and take the oldest accepted job.
    /// The executor must call complete exactly once for each dispatched job,
    /// even if it fails, panics or is cooperatively cancelled.
    pub fn dispatch(&mut self) -> Option<T> {
        if self.state == State::Closed || self.active >= self.max_threads {
            return None;
        }
        let job = self.pending.pop_front()?;
        self.active += 1;
        Some(job)
    }

    pub fn complete(&mut self) -> bool {
        if self.active == 0 {
            return false;
        }
        self.active -= 1;
        self.close_if_idle();
        true
    }

    /// Remove queued work without changing the order of retained jobs.
    pub fn cancel_pending(&mut self, matches: impl FnMut(&T) -> bool) -> Option<T> {
        let index = self.pending.iter().position(matches)?;
        let job = self.pending.remove(index);
        self.close_if_idle();
        job
    }

    /// Reject new work while permitting already accepted work to drain.
    pub fn drain(&mut self) {
        if self.state == State::Open {
            self.state = State::Draining;
        }
        self.close_if_idle();
    }

    /// Stop dispatching and return undispatched work to the executor.
    /// Active jobs still occupy their slots until they actually exit.
    pub fn stop(&mut self) -> VecDeque<T> {
        self.state = State::Draining;
        let pending = std::mem::take(&mut self.pending);
        self.close_if_idle();
        pending
    }

    fn close_if_idle(&mut self) {
        if self.state == State::Draining && self.active == 0 && self.pending.is_empty() {
            self.state = State::Closed;
        }
    }
}
