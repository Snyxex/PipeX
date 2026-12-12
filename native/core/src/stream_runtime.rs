//! Synchronous bounded streaming driver. Async adapters must supply a sink
//! that honors backpressure; no internal queue or background task is created.
use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InputLimit,
    OutputLimit,
    ChunkLimit,
    Aborted,
    Timeout,
    Sink,
    Transform,
    Finished,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_input: u64,
    pub max_output: u64,
    pub max_chunk: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Finished,
    Failed(Error),
}

/// Return Aborted or Timeout when an operation should stop.
pub trait Control {
    fn check(&self) -> Result<(), Error>;
}

impl<F: Fn() -> Result<(), Error>> Control for F {
    fn check(&self) -> Result<(), Error> {
        self()
    }
}

/// A transform must bound its own working memory, propagate output failures
/// and avoid emitting unauthenticated plaintext. Drop releases its resources.
pub trait Transform {
    fn push(&mut self, input: &[u8], output: &mut dyn Write) -> Result<(), Error>;
    fn finish(&mut self, output: &mut dyn Write) -> Result<(), Error>;
}

pub struct Driver<T> {
    transform: Option<T>,
    limits: Limits,
    state: State,
    input_bytes: u64,
    output_bytes: u64,
}

struct Output<'a, W, C> {
    sink: &'a mut W,
    control: &'a C,
    total: &'a mut u64,
    limit: u64,
    failure: Option<Error>,
}

impl<W: Write, C: Control> Output<'_, W, C> {
    fn fail(&mut self, error: Error) -> io::Error {
        self.failure = Some(error);
        io::Error::other("PipeX stream output failed")
    }
}

impl<W: Write, C: Control> Write for Output<'_, W, C> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if let Some(error) = self.failure {
            return Err(self.fail(error));
        }
        if let Err(error) = self.control.check() {
            return Err(self.fail(error));
        }
        if data.len() as u64 > self.limit - *self.total {
            return Err(self.fail(Error::OutputLimit));
        }
        match self.sink.write(data) {
            Ok(n) if n <= data.len() && (n != 0 || data.is_empty()) => {
                *self.total += n as u64;
                Ok(n)
            }
            _ => Err(self.fail(Error::Sink)),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(error) = self.failure {
            return Err(self.fail(error));
        }
        if let Err(error) = self.control.check() {
            return Err(self.fail(error));
        }
        self.sink.flush().map_err(|_| self.fail(Error::Sink))
    }
}

impl<T: Transform> Driver<T> {
    pub fn new(transform: T, limits: Limits) -> Self {
        Self {
            transform: Some(transform),
            limits,
            state: State::Open,
            input_bytes: 0,
            output_bytes: 0,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn counts(&self) -> (u64, u64) {
        (self.input_bytes, self.output_bytes)
    }

    fn fail(&mut self, error: Error) -> Error {
        self.state = State::Failed(error);
        self.transform = None;
        error
    }

    fn ready(&mut self, control: &impl Control) -> Result<(), Error> {
        match self.state {
            State::Finished => return Err(Error::Finished),
            State::Failed(error) => return Err(error),
            State::Open => {}
        }
        control.check().map_err(|error| self.fail(error))
    }

    pub fn push(
        &mut self,
        input: &[u8],
        sink: &mut impl Write,
        control: &impl Control,
    ) -> Result<(), Error> {
        self.ready(control)?;
        if input.len() > self.limits.max_chunk {
            return Err(self.fail(Error::ChunkLimit));
        }
        if input.len() as u64 > self.limits.max_input - self.input_bytes {
            return Err(self.fail(Error::InputLimit));
        }
        self.input_bytes += input.len() as u64;
        self.execute(Some(input), sink, control)
    }

    pub fn finish(&mut self, sink: &mut impl Write, control: &impl Control) -> Result<(), Error> {
        self.ready(control)?;
        self.execute(None, sink, control)?;
        self.transform = None;
        self.state = State::Finished;
        Ok(())
    }

    pub fn abort(&mut self) {
        if self.state == State::Open {
            self.fail(Error::Aborted);
        }
    }

    fn execute(
        &mut self,
        input: Option<&[u8]>,
        sink: &mut impl Write,
        control: &impl Control,
    ) -> Result<(), Error> {
        let mut output = Output {
            sink,
            control,
            total: &mut self.output_bytes,
            limit: self.limits.max_output,
            failure: None,
        };
        let transform = self.transform.as_mut().expect("open driver has transform");
        let result = match input {
            Some(bytes) => transform.push(bytes, &mut output),
            None => transform
                .finish(&mut output)
                .and_then(|()| output.flush().map_err(|_| Error::Sink)),
        };
        let failure = output
            .failure
            .or_else(|| result.err())
            .or_else(|| control.check().err());
        match failure {
            Some(error) => Err(self.fail(error)),
            None => Ok(()),
        }
    }
}

/// Dependency-free identity transform used for driver tests.
pub struct Identity;

impl Transform for Identity {
    fn push(&mut self, input: &[u8], output: &mut dyn Write) -> Result<(), Error> {
        output.write_all(input).map_err(|_| Error::Sink)
    }

    fn finish(&mut self, _: &mut dyn Write) -> Result<(), Error> {
        Ok(())
    }
}
