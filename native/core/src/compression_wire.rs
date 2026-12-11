//! Internal compression framing. External codec implementations are separate.
use crate::pipeline::Limits;
use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Codec {
    None = 0,
    Gzip = 1,
    Brotli = 2,
    Zstd = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    MissingHeader,
    UnsupportedCodec,
    Configuration,
    InputLimit,
    OutputLimit,
    Allocation,
    Provider,
}

impl Codec {
    pub fn from_header(byte: u8) -> Result<Self, Error> {
        match byte {
            0 => Ok(Self::None),
            1 => Ok(Self::Gzip),
            2 => Ok(Self::Brotli),
            3 => Ok(Self::Zstd),
            _ => Err(Error::UnsupportedCodec),
        }
    }

    pub fn level(self, requested: Option<i32>) -> Result<Option<i32>, Error> {
        match (self, requested) {
            (Self::None, None) => Ok(None),
            (Self::Gzip, None) => Ok(Some(6)),
            (Self::Brotli, None) => Ok(Some(11)),
            (Self::Zstd, None) => Ok(Some(3)),
            (Self::Gzip, Some(n @ 0..=9))
            | (Self::Brotli, Some(n @ 0..=11))
            | (Self::Zstd, Some(n @ 1..=22)) => Ok(Some(n)),
            _ => Err(Error::Configuration),
        }
    }
}

/// A bounded destination for trusted codec implementations. This limits
/// collected output, not the codec's own internal allocations.
pub struct BoundedOutput {
    bytes: Vec<u8>,
    limit: u64,
    failure: Option<Error>,
}

impl BoundedOutput {
    fn new(limit: u64) -> Self {
        Self {
            bytes: Vec::new(),
            limit,
            failure: None,
        }
    }

    fn append(&mut self, data: &[u8]) -> Result<(), Error> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        let result = if data.len() as u64 > self.limit - self.bytes.len() as u64 {
            Err(Error::OutputLimit)
        } else {
            self.bytes
                .try_reserve_exact(data.len())
                .map_err(|_| Error::Allocation)
                .map(|()| self.bytes.extend_from_slice(data))
        };
        if let Err(error) = result {
            self.failure = Some(error);
        }
        result
    }

    fn finish(self, provider: Result<(), Error>) -> Result<Vec<u8>, Error> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        provider?;
        Ok(self.bytes)
    }
}

impl Write for BoundedOutput {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.append(data)
            .map(|()| data.len())
            .map_err(|_| io::Error::other("PipeX bounded output failed"))
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.failure.is_some() {
            Err(io::Error::other("PipeX bounded output failed"))
        } else {
            Ok(())
        }
    }
}

/// Trusted providers must separately enforce their own memory/window limits
/// and validate complete input, checksums and EOF according to the codec.
pub trait Provider {
    fn compress(
        &self,
        codec: Codec,
        level: i32,
        input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error>;

    fn decompress(
        &self,
        codec: Codec,
        input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error>;
}

fn check_input(input: &[u8], limits: Limits) -> Result<(), Error> {
    if input.len() as u64 > limits.max_input.max(limits.max_output) {
        return Err(Error::InputLimit);
    }
    Ok(())
}

pub fn encode(
    input: &[u8],
    codec: Codec,
    level: Option<i32>,
    limits: Limits,
    provider: &impl Provider,
) -> Result<Vec<u8>, Error> {
    check_input(input, limits)?;
    let level = codec.level(level)?;
    if limits.max_output == 0 || (codec != Codec::None && limits.max_output == 1) {
        return Err(Error::OutputLimit);
    }
    let mut output = BoundedOutput::new(limits.max_output);
    output.append(&[codec as u8])?;
    let result = match level {
        None => output.append(input),
        Some(level) => provider.compress(codec, level, input, &mut output),
    };
    output.finish(result)
}

pub fn decode(
    input: &[u8],
    limits: Limits,
    provider: &impl Provider,
) -> Result<Vec<u8>, Error> {
    check_input(input, limits)?;
    let (&header, payload) = input.split_first().ok_or(Error::MissingHeader)?;
    let codec = Codec::from_header(header)?;
    let mut output = BoundedOutput::new(limits.max_output);
    let result = if codec == Codec::None {
        output.append(payload)
    } else {
        provider.decompress(codec, payload, &mut output)
    };
    output.finish(result)
}
