//! Internal engine owner joining operation admission and native workers.
use crate::operation_runtime::{self, Manager, Token};
use crate::worker_pool::{self, Pool, Task, Ticket};
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub max_operations: usize,
    pub max_input: usize,
    pub max_output: usize,
    pub timeout_ms: u64,
    pub worker_threads: usize,
    pub worker_queue: usize,
    pub worker_input_budget: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Configuration,
    InputLimit,
    Operation(operation_runtime::Error),
    Worker(worker_pool::Error),
}

pub struct Engine {
    config: Config,
    operations: Manager,
    workers: Pool,
}

pub struct Request {
    id: u64,
    token: Token,
    ticket: Ticket,
}

impl Request {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn cancellation_token(&self) -> Token {
        self.token.clone()
    }

    pub fn cancel(&self) {
        self.token.cancel();
        self.ticket.cancel();
    }

    /// Blocking wait, for native callers only.
    pub fn wait(self) -> Result<Vec<u8>, Error> {
        self.ticket.wait().map_err(Error::Worker)
    }
}

impl Engine {
    pub fn new(config: Config) -> Result<Self, Error> {
        if config.max_input == 0 || config.max_output == 0 || config.timeout_ms > 0x7fff_ffff {
            return Err(Error::Configuration);
        }
        let operations = Manager::new(config.max_operations).map_err(Error::Operation)?;
        let workers = Pool::new(
            config.worker_threads,
            config.worker_queue,
            config.worker_input_budget,
        )
        .map_err(Error::Worker)?;
        Ok(Self {
            config,
            operations,
            workers,
        })
    }

    /// Admit external input once, and keep the operation lease with the
    /// accepted job until it settles. A rejected job releases the lease.
    pub fn submit(&self, input: Vec<u8>, task: Task) -> Result<Request, Error> {
        if input.len() > self.config.max_input {
            return Err(Error::InputLimit);
        }
        let mut operation = self
            .operations
            .start(self.config.timeout_ms)
            .map_err(Error::Operation)?;
        let id = operation.id().map_err(Error::Operation)?;
        let token = operation.token().map_err(Error::Operation)?;
        let work = operation.track().map_err(Error::Operation)?;
        let ticket = self
            .workers
            .submit_tracked(input, self.config.max_output, work, task)
            .map_err(Error::Worker)?;
        operation.finish();
        Ok(Request { id, token, ticket })
    }

    pub fn active_operations(&self) -> usize {
        self.operations.active()
    }

    pub fn worker_counts(&self) -> (usize, usize, usize) {
        self.workers.counts()
    }

    pub fn shutdown(&mut self, force: bool, grace: Duration) -> Result<(), Error> {
        self.workers.shutdown(force, grace).map_err(Error::Worker)
    }
}
