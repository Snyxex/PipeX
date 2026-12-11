//! Incremental structural validation for the PipeX MessagePack profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Incomplete,
    Size,
    Count,
}

#[derive(Clone, Copy)]
enum Kind {
    Payload,
    Extension,
    Array,
    Map,
}

#[derive(Clone, Copy)]
enum State {
    Token,
    Length { kind: Kind, left: u8, value: u64 },
    ExtensionType { payload: u64 },
    Payload(u64),
}

pub struct Scanner {
    max_bytes: u64,
    max_frames: u64,
    bytes: u64,
    values: u64,
    frames: u64,
    state: State,
    failure: Option<Error>,
}

impl Scanner {
    pub fn new(max_bytes: u64, max_frames: u64) -> Self {
        Self {
            max_bytes,
            max_frames,
            bytes: 0,
            values: 1,
            frames: 0,
            state: State::Token,
            failure: None,
        }
    }

    /// Return the cumulative completed frame count. A scan failure is terminal.
    pub fn scan(&mut self, chunk: &[u8]) -> Result<u64, Error> {
        self.scan_with_boundaries(chunk, |_| {})
    }

    /// Report completed frame ends as exclusive offsets within this chunk.
    /// No offset is reported for an incomplete or rejected frame. Earlier
    /// callbacks remain observable if a later frame fails in the same chunk.
    /// The caller owns the input and must not treat a boundary as authentication.
    pub fn scan_with_boundaries(
        &mut self,
        mut chunk: &[u8],
        mut on_boundary: impl FnMut(usize),
    ) -> Result<u64, Error> {
        let chunk_len = chunk.len();
        if let Some(error) = self.failure {
            return Err(error);
        }
        while let Some((&byte, rest)) = chunk.split_first() {
            let previous_frames = self.frames;
            let result = match self.state {
                State::Payload(left) => {
                    let n = usize::try_from(left).unwrap_or(usize::MAX).min(chunk.len());
                    chunk = &chunk[n..];
                    self.state = Self::payload(left - n as u64);
                    self.consume(n as u64)
                }
                state => {
                    chunk = rest;
                    self.consume(1).and_then(|()| self.header(state, byte))
                }
            };
            if let Err(error) = result.and_then(|()| self.complete()) {
                self.failure = Some(error);
                return Err(error);
            }
            if self.frames != previous_frames {
                on_boundary(chunk_len - chunk.len());
            }
        }
        Ok(self.frames)
    }

    pub fn finish(self) -> Result<u64, Error> {
        if let Some(error) = self.failure {
            return Err(error);
        }
        if self.bytes != 0 {
            return Err(Error::Incomplete);
        }
        Ok(self.frames)
    }

    fn consume(&mut self, n: u64) -> Result<(), Error> {
        self.bytes = self
            .bytes
            .checked_add(n)
            .filter(|v| *v <= self.max_bytes)
            .ok_or(Error::Size)?;
        Ok(())
    }

    fn complete(&mut self) -> Result<(), Error> {
        if self.values == 0 && matches!(self.state, State::Token) {
            self.frames = self
                .frames
                .checked_add(1)
                .filter(|v| *v <= self.max_frames)
                .ok_or(Error::Count)?;
            self.bytes = 0;
            self.values = 1;
        }
        Ok(())
    }

    fn payload(n: u64) -> State {
        if n == 0 {
            State::Token
        } else {
            State::Payload(n)
        }
    }

    fn reserve(&self, extra: u64) -> Result<(), Error> {
        if self
            .values
            .checked_add(extra)
            .is_some_and(|n| n <= self.max_bytes - self.bytes)
        {
            Ok(())
        } else {
            Err(Error::Size)
        }
    }

    fn children(&mut self, n: u64) -> Result<(), Error> {
        // Match the exact integer range of the TS scanner's outstanding value count.
        self.values = self
            .values
            .checked_add(n)
            .filter(|v| *v < (1 << 53))
            .ok_or(Error::Invalid)?;
        self.reserve(0)
    }

    fn length(&mut self, kind: Kind, n: u64) -> Result<(), Error> {
        self.state = State::Token;
        match kind {
            Kind::Array => self.children(n),
            Kind::Map => self.children(n.checked_mul(2).ok_or(Error::Invalid)?),
            Kind::Extension => {
                self.reserve(n.checked_add(1).ok_or(Error::Size)?)?;
                self.state = State::ExtensionType { payload: n };
                Ok(())
            }
            Kind::Payload => {
                self.reserve(n)?;
                self.state = Self::payload(n);
                Ok(())
            }
        }
    }

    fn header(&mut self, state: State, byte: u8) -> Result<(), Error> {
        match state {
            State::ExtensionType { payload } => {
                match byte {
                    0x65 | 0x73 | 0x78 => self.children(1)?,
                    0x00 | 0x42 | 0x74 | 0xff => (),
                    _ => return Err(Error::Invalid),
                }
                self.reserve(payload)?;
                self.state = Self::payload(payload);
                Ok(())
            }
            State::Length { kind, left, value } => {
                // Each length header contains at most four bytes.
                let value = (value << 8) | u64::from(byte);
                if left == 1 {
                    self.length(kind, value)
                } else {
                    self.state = State::Length {
                        kind,
                        left: left - 1,
                        value,
                    };
                    Ok(())
                }
            }
            State::Token => self.token(byte),
            State::Payload(_) => unreachable!("payload is consumed in slices"),
        }
    }

    fn token(&mut self, byte: u8) -> Result<(), Error> {
        use Kind::*;
        self.values = self.values.checked_sub(1).ok_or(Error::Invalid)?;
        let (kind, left) = match byte {
            0x00..=0x7f | 0xe0..=0xff | 0xc0 | 0xc2 | 0xc3 => return Ok(()),
            0xc1 => return Err(Error::Invalid),
            0x80..=0x8f => return self.length(Map, u64::from(byte & 15)),
            0x90..=0x9f => return self.length(Array, u64::from(byte & 15)),
            0xa0..=0xbf => return self.length(Payload, u64::from(byte & 31)),
            0xc4 | 0xd9 => (Payload, 1),
            0xc5 | 0xda => (Payload, 2),
            0xc6 | 0xdb => (Payload, 4),
            0xc7 => (Extension, 1),
            0xc8 => (Extension, 2),
            0xc9 => (Extension, 4),
            0xdc => (Array, 2),
            0xdd => (Array, 4),
            0xde => (Map, 2),
            0xdf => (Map, 4),
            0xcc | 0xd0 => return self.length(Payload, 1),
            0xcd | 0xd1 => return self.length(Payload, 2),
            0xca | 0xce | 0xd2 => return self.length(Payload, 4),
            0xcb | 0xcf | 0xd3 => return self.length(Payload, 8),
            0xd4..=0xd8 => return self.length(Extension, 1 << (byte - 0xd4)),
        };
        self.state = State::Length {
            kind,
            left,
            value: 0,
        };
        Ok(())
    }
}
