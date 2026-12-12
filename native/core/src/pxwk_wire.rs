//! Incremental PXWK v1 framing. Frames are opaque worker outputs.
pub const MAGIC: [u8; 5] = *b"PXWK\x01";
pub const END: [u8; 4] = [255; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Header,
    Incomplete,
    Trailing,
    InputLimit,
    OutputLimit,
    FrameLimit,
    FrameCount,
    Allocation,
    Consumer,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_input: u64,
    pub max_frame_bytes: u32,
    pub max_frames: u64,
}

pub fn frame_header(len: usize, max_frame_bytes: u32) -> Result<[u8; 4], Error> {
    let len = u32::try_from(len).map_err(|_| Error::FrameLimit)?;
    if len > max_frame_bytes.min(u32::MAX - 1) {
        return Err(Error::FrameLimit);
    }
    Ok(len.to_be_bytes())
}

#[derive(Clone, Copy)]
enum State {
    Magic,
    Length,
    Payload(usize),
    End,
    Failed(Error),
}

pub struct Decoder {
    limits: Limits,
    state: State,
    header: [u8; 5],
    used: usize,
    payload: Vec<u8>,
    input_bytes: u64,
    frames: u64,
}

impl Decoder {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            state: State::Magic,
            header: [0; 5],
            used: 0,
            payload: Vec::new(),
            input_bytes: 0,
            frames: 0,
        }
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Synchronously deliver complete frames, including empty frames.
    /// The consumer owns downstream output limits and transformation.
    /// A later error cannot retract frames delivered earlier.
    pub fn push(
        &mut self,
        input: &[u8],
        mut consume: impl FnMut(&[u8]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if let State::Failed(error) = self.state {
            return Err(error);
        }
        let result = self.consume(input, &mut consume);
        if let Err(error) = result {
            self.state = State::Failed(error);
            self.payload = Vec::new();
        }
        result
    }

    fn consume(
        &mut self,
        mut input: &[u8],
        consume: &mut impl FnMut(&[u8]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if input.len() as u64 > self.limits.max_input - self.input_bytes {
            return Err(Error::InputLimit);
        }
        self.input_bytes += input.len() as u64;
        while !input.is_empty() {
            match self.state {
                State::Magic | State::Length => {
                    let target = if matches!(self.state, State::Magic) {
                        5
                    } else {
                        4
                    };
                    let count = (target - self.used).min(input.len());
                    self.header[self.used..self.used + count].copy_from_slice(&input[..count]);
                    self.used += count;
                    input = &input[count..];
                    if self.used != target {
                        continue;
                    }
                    self.used = 0;
                    if matches!(self.state, State::Magic) {
                        if self.header != MAGIC {
                            return Err(Error::Header);
                        }
                        self.state = State::Length;
                        continue;
                    }
                    let len =
                        u32::from_be_bytes(self.header[..4].try_into().map_err(|_| Error::Header)?);
                    if len == u32::MAX {
                        self.state = State::End;
                        continue;
                    }
                    if len > self.limits.max_frame_bytes {
                        return Err(Error::FrameLimit);
                    }
                    if self.frames >= self.limits.max_frames {
                        return Err(Error::FrameCount);
                    }
                    if len == 0 {
                        consume(&[])?;
                        self.frames += 1;
                    } else {
                        self.state = State::Payload(len as usize);
                    }
                }
                State::Payload(len) => {
                    let count = (len - self.payload.len()).min(input.len());
                    self.payload
                        .try_reserve_exact(count)
                        .map_err(|_| Error::Allocation)?;
                    self.payload.extend_from_slice(&input[..count]);
                    input = &input[count..];
                    if self.payload.len() == len {
                        consume(&self.payload)?;
                        self.frames += 1;
                        self.payload.clear();
                        self.state = State::Length;
                    }
                }
                State::End => return Err(Error::Trailing),
                State::Failed(error) => return Err(error),
            }
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<(), Error> {
        match self.state {
            State::End => Ok(()),
            State::Failed(error) => Err(error),
            _ => {
                self.state = State::Failed(Error::Incomplete);
                self.payload = Vec::new();
                Err(Error::Incomplete)
            }
        }
    }
}

/// Encode already transformed frames with exact aggregate output accounting.
/// No worker execution or asynchronous stream bridge is performed here.
pub fn encode(frames: &[&[u8]], limits: Limits, max_output: u64) -> Result<Vec<u8>, Error> {
    if frames.len() as u64 > limits.max_frames {
        return Err(Error::FrameCount);
    }
    let mut total = 9u64;
    let mut input_bytes = 0u64;
    for frame in frames {
        frame_header(frame.len(), limits.max_frame_bytes)?;
        input_bytes = input_bytes
            .checked_add(frame.len() as u64)
            .ok_or(Error::InputLimit)?;
        if input_bytes > limits.max_input {
            return Err(Error::InputLimit);
        }
        total = total
            .checked_add(4 + frame.len() as u64)
            .ok_or(Error::OutputLimit)?;
    }
    if total > max_output {
        return Err(Error::OutputLimit);
    }
    let size = usize::try_from(total).map_err(|_| Error::OutputLimit)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(size)
        .map_err(|_| Error::Allocation)?;
    output.extend_from_slice(&MAGIC);
    for frame in frames {
        output.extend_from_slice(&frame_header(frame.len(), limits.max_frame_bytes)?);
        output.extend_from_slice(frame);
    }
    output.extend_from_slice(&END);
    Ok(output)
}
