//! Trusted native binary jobs; no JavaScript callbacks or NAPI entry points.
use crate::operation_runtime::{self, Work};
use crate::worker_scheduler::{self, Scheduler, State};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Admission(worker_scheduler::Error),
    InputBudget,
    OutputBudget,
    IdExhausted,
    Spawn,
    Aborted,
    Timeout,
    Panic,
    Task,
    Disconnected,
}

pub struct Context {
    cancelled: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    deadline: Option<Instant>,
    pub max_output: usize,
    work: Option<Work>,
}

impl Context {
    pub fn check(&self) -> Result<(), Error> {
        if self.cancelled.load(Ordering::Acquire) || self.stopping.load(Ordering::Acquire) {
            return Err(Error::Aborted);
        }
        if let Some(work) = &self.work {
            work.token().check().map_err(|error| match error {
                operation_runtime::Error::Aborted => Error::Aborted,
                operation_runtime::Error::Timeout => Error::Timeout,
                _ => Error::Task,
            })?;
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(Error::Timeout);
        }
        Ok(())
    }
}

/// Trusted functions must check context during long operations, bound their
/// internal allocations and never allocate output beyond context.max_output.
pub type Task = fn(Vec<u8>, &Context) -> Result<Vec<u8>, Error>;

struct Job {
    input: Vec<u8>,
    charge: usize,
    task: Task,
    context: Context,
    result: mpsc::SyncSender<Result<Vec<u8>, Error>>,
}

struct Queue {
    scheduler: Scheduler<Job>,
    retained: usize,
    next_id: u64,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    stopping: Arc<AtomicBool>,
    max_retained_input: usize,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|error| error.into_inner())
    }
}

pub struct Ticket {
    id: u64,
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<Vec<u8>, Error>>,
}

impl Ticket {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Cooperative cancellation; queued jobs are settled when dispatched
    /// or stopped. No running thread is forcibly terminated.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Blocking wait. Do not call on the Node event loop.
    pub fn wait(self) -> Result<Vec<u8>, Error> {
        self.result.recv().map_err(|_| Error::Disconnected)?
    }
}

pub struct Pool {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Pool {
    pub fn new(
        max_threads: usize,
        max_queue: usize,
        max_retained_input: usize,
    ) -> Result<Self, Error> {
        let scheduler = Scheduler::new(max_threads, max_queue).map_err(Error::Admission)?;
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                scheduler,
                retained: 0,
                next_id: 1,
            }),
            wake: Condvar::new(),
            stopping: Arc::new(AtomicBool::new(false)),
            max_retained_input,
        });
        let mut pool = Self {
            shared,
            threads: Vec::new(),
        };
        for index in 0..max_threads {
            let shared = pool.shared.clone();
            match thread::Builder::new()
                .name(format!("pipex-native-{index}"))
                .spawn(move || worker(&shared))
            {
                Ok(thread) => pool.threads.push(thread),
                Err(_) => {
                    pool.stop();
                    for thread in pool.threads.drain(..) {
                        let _ = thread.join();
                    }
                    return Err(Error::Spawn);
                }
            }
        }
        Ok(pool)
    }

    /// The deadline is absolute and includes time spent in the queue.
    /// Input capacity remains charged until the task actually exits.
    pub fn submit(
        &self,
        input: Vec<u8>,
        max_output: usize,
        deadline: Option<Instant>,
        task: Task,
    ) -> Result<Ticket, Error> {
        self.submit_inner(input, max_output, deadline, task, None)
    }

    /// Keep the operation lease inside the queued/running job, not its ticket.
    pub(crate) fn submit_tracked(
        &self,
        input: Vec<u8>,
        max_output: usize,
        work: Work,
        task: Task,
    ) -> Result<Ticket, Error> {
        let deadline = work.token().deadline();
        self.submit_inner(input, max_output, deadline, task, Some(work))
    }

    fn submit_inner(
        &self,
        input: Vec<u8>,
        max_output: usize,
        deadline: Option<Instant>,
        task: Task,
        work: Option<Work>,
    ) -> Result<Ticket, Error> {
        let charge = input.capacity();
        let mut queue = self.shared.lock();
        if queue.scheduler.state() != State::Open {
            return Err(Error::Admission(worker_scheduler::Error::Closed));
        }
        if charge > self.shared.max_retained_input - queue.retained {
            return Err(Error::InputBudget);
        }
        let id = queue.next_id;
        let next_id = id.checked_add(1).ok_or(Error::IdExhausted)?;
        let cancelled = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::sync_channel(1);
        let job = Job {
            input,
            charge,
            task,
            context: Context {
                cancelled: cancelled.clone(),
                stopping: self.shared.stopping.clone(),
                deadline,
                max_output,
                work,
            },
            result: sender,
        };
        queue
            .scheduler
            .submit(job)
            .map_err(|(error, _)| Error::Admission(error))?;
        queue.retained += charge;
        queue.next_id = next_id;
        drop(queue);
        self.shared.wake.notify_one();
        Ok(Ticket {
            id,
            cancelled,
            result: receiver,
        })
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let queue = self.shared.lock();
        let (active, pending) = queue.scheduler.counts();
        (active, pending, queue.retained)
    }

    pub fn drain(&self) {
        self.shared.lock().scheduler.drain();
        self.shared.wake.notify_all();
    }

    /// Settle queued work and request cooperative cancellation of active work.
    pub fn stop(&self) {
        let mut queue = self.shared.lock();
        self.shared.stopping.store(true, Ordering::Release);
        let pending = queue.scheduler.stop();
        for job in &pending {
            queue.retained -= job.charge;
        }
        drop(queue);
        for job in pending {
            let Job {
                input,
                context,
                result,
                ..
            } = job;
            drop(input);
            drop(context);
            let _ = result.send(Err(Error::Aborted));
        }
        self.shared.wake.notify_all();
    }

    /// Blocking shutdown with a grace period. Timeout requests cancellation
    /// and leaves join handles available for a subsequent shutdown call.
    pub fn shutdown(&mut self, force: bool, grace: Duration) -> Result<(), Error> {
        if force {
            self.stop();
        } else {
            self.drain();
        }
        let started = Instant::now();
        let mut queue = self.shared.lock();
        while queue.scheduler.state() != State::Closed {
            let remaining = grace.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                drop(queue);
                self.stop();
                return Err(Error::Timeout);
            }
            let (next, _) = self
                .shared
                .wake
                .wait_timeout(queue, remaining)
                .unwrap_or_else(|error| error.into_inner());
            queue = next;
        }
        drop(queue);
        let mut failed = false;
        for thread in self.threads.drain(..) {
            failed |= thread.join().is_err();
        }
        if failed {
            Err(Error::Panic)
        } else {
            Ok(())
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // Never block indefinitely in Drop. Explicit shutdown is required for
        // a join guarantee; non-cooperative tasks may outlive this owner.
        self.stop();
    }
}

fn worker(shared: &Shared) {
    loop {
        let job = {
            let mut queue = shared.lock();
            loop {
                if let Some(job) = queue.scheduler.dispatch() {
                    break job;
                }
                if queue.scheduler.state() == State::Closed {
                    return;
                }
                queue = shared
                    .wake
                    .wait(queue)
                    .unwrap_or_else(|error| error.into_inner());
            }
        };
        let Job {
            input,
            charge,
            task,
            context,
            result,
        } = job;
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            context.check()?;
            let output = task(input, &context)?;
            context.check()?;
            if output.len() > context.max_output {
                return Err(Error::OutputBudget);
            }
            Ok(output)
        }))
        .unwrap_or(Err(Error::Panic));
        {
            let mut queue = shared.lock();
            queue.retained -= charge;
            queue.scheduler.complete();
        }
        drop(context);
        let _ = result.send(outcome);
        shared.wake.notify_all();
    }
}
