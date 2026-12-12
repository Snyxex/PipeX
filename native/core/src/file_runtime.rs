//! File transaction orchestration over already acquired secure capabilities.
//! This module does not resolve paths or implement platform-specific opens.
use crate::stream_runtime::{Control, Driver, Error as StreamError, Limits, Transform};
use std::io::{Read, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidChunkSize,
    Allocation,
    Read,
    Stream(StreamError),
    Commit,
}

/// Trusted platform backend contract: acquire pinned regular-file handles,
/// reject aliases and unsafe paths, stage output privately, and atomically
/// publish relative to the pinned destination directory. Drop must discard
/// uncommitted output and release handles. No path-based fallback is allowed.
pub trait Transaction {
    type Source: Read;
    type Destination: Write;

    fn parts(&mut self) -> (&mut Self::Source, &mut Self::Destination);

    /// Consume the transaction. On failure, Drop must clean up staged output.
    /// Success is the publication point; it cannot be rolled back.
    fn commit(self) -> Result<(), Error>;
}

/// Process an already acquired file transaction with one bounded read buffer.
/// Cancellation is checked before reads and immediately before publication.
/// Blocking I/O itself is not interruptible by this synchronous driver.
pub fn run<T: Transform>(
    mut transaction: impl Transaction,
    transform: T,
    limits: Limits,
    control: &impl Control,
) -> Result<(u64, u64), Error> {
    control.check().map_err(Error::Stream)?;
    if limits.max_chunk == 0 {
        return Err(Error::InvalidChunkSize);
    }
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(limits.max_chunk)
        .map_err(|_| Error::Allocation)?;
    buffer.resize(limits.max_chunk, 0);
    let mut driver = Driver::new(transform, limits);
    {
        let (source, destination) = transaction.parts();
        loop {
            control.check().map_err(Error::Stream)?;
            let count = match source.read(&mut buffer) {
                Ok(n) if n <= buffer.len() => n,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                _ => return Err(Error::Read),
            };
            if count == 0 {
                break;
            }
            driver
                .push(&buffer[..count], destination, control)
                .map_err(Error::Stream)?;
        }
        driver.finish(destination, control).map_err(Error::Stream)?;
    }
    control.check().map_err(Error::Stream)?;
    let counts = driver.counts();
    transaction.commit()?;
    Ok(counts)
}
