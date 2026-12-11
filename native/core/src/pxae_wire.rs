//! Structural PXAE v1 parsing and sizing, not cryptographic authentication.
//! The EncryptionPlugin version is 4.0.0; the wire version is 1.
pub const HEADER_BYTES: usize = 28;
pub const FRAME_HEADER_BYTES: usize = 13;
pub const TAG_BYTES: usize = 16;
pub const FRAME_OVERHEAD: u64 = 29;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Aes256Gcm,
    ChaCha20Poly1305,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InputLimit,
    OutputLimit,
    FrameLimit,
    FrameCount,
    Incomplete,
    Header,
    Version,
    FrameType,
    Sequence,
    MissingFinal,
    Trailing,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_input: u64,
    pub max_output: u64,
    pub max_frame_bytes: u64,
    pub max_frames: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Header<'a> {
    pub algorithm: Algorithm,
    pub frame_size: u32,
    pub salt: &'a [u8],
    pub bytes: &'a [u8],
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub frame_size: u32,
    pub data_frames: u64,
    pub output_bytes: u64,
}

pub fn plan(plaintext_bytes: u64, requested: Option<u32>, limits: Limits) -> Result<Plan, Error> {
    if plaintext_bytes > limits.max_input.max(limits.max_output) {
        return Err(Error::InputLimit);
    }
    let capacity = limits
        .max_frame_bytes
        .checked_sub(FRAME_OVERHEAD)
        .filter(|n| *n > 0)
        .ok_or(Error::FrameLimit)?;
    let frame_size = requested.unwrap_or(capacity.min(65536) as u32);
    if frame_size == 0 || u64::from(frame_size) > capacity {
        return Err(Error::FrameLimit);
    }
    let data_frames = plaintext_bytes.div_ceil(u64::from(frame_size));
    if data_frames > limits.max_frames {
        return Err(Error::FrameCount);
    }
    let output_bytes = data_frames
        .checked_add(1)
        .and_then(|n| n.checked_mul(FRAME_OVERHEAD))
        .and_then(|n| n.checked_add(HEADER_BYTES as u64))
        .and_then(|n| n.checked_add(plaintext_bytes))
        .filter(|n| *n <= limits.max_output)
        .ok_or(Error::OutputLimit)?;
    Ok(Plan {
        frame_size,
        data_frames,
        output_bytes,
    })
}

pub fn parse_header(input: &[u8], limits: Limits) -> Result<Header<'_>, Error> {
    let bytes = input.get(..HEADER_BYTES).ok_or(Error::Incomplete)?;
    if &bytes[..4] != b"PXAE" {
        return Err(Error::Header);
    }
    if bytes[4] != 1 {
        return Err(Error::Version);
    }
    let algorithm = match bytes[5] {
        1 => Algorithm::Aes256Gcm,
        2 => Algorithm::ChaCha20Poly1305,
        _ => return Err(Error::Header),
    };
    if bytes[6..8] != [0, 0] {
        return Err(Error::Header);
    }
    let frame_size = u32::from_be_bytes(bytes[8..12].try_into().map_err(|_| Error::Header)?);
    if frame_size == 0
        || u64::from(frame_size) + FRAME_OVERHEAD > limits.max_frame_bytes
    {
        return Err(Error::FrameLimit);
    }
    Ok(Header {
        algorithm,
        frame_size,
        salt: &bytes[12..28],
        bytes,
    })
}

/// Validate a complete packet without allocation or exposing plaintext.
/// The final marker is only structurally checked here; AEAD must authenticate
/// every header, ciphertext and tag before accepting a packet.
pub fn scan(input: &[u8], limits: Limits) -> Result<Plan, Error> {
    if input.len() as u64 > limits.max_input.max(limits.max_output) {
        return Err(Error::InputLimit);
    }
    let header = parse_header(input, limits)?;
    let mut rest = &input[HEADER_BYTES..];
    let mut sequence = 0u64;
    let mut data_frames = 0u64;
    let mut plaintext_bytes = 0u64;
    while !rest.is_empty() {
        let frame_header = rest.get(..FRAME_HEADER_BYTES).ok_or(Error::Incomplete)?;
        let observed = u64::from_be_bytes(
            frame_header[1..9].try_into().map_err(|_| Error::Incomplete)?,
        );
        if observed != sequence {
            return Err(Error::Sequence);
        }
        let is_final = match frame_header[0] {
            1 => false,
            2 => true,
            _ => return Err(Error::FrameType),
        };
        let len = u32::from_be_bytes(
            frame_header[9..13].try_into().map_err(|_| Error::Incomplete)?,
        );
        if is_final && len != 0 {
            return Err(Error::FrameType);
        }
        if len > header.frame_size {
            return Err(Error::FrameLimit);
        }
        if !is_final {
            data_frames = data_frames.checked_add(1).ok_or(Error::FrameCount)?;
            if data_frames > limits.max_frames {
                return Err(Error::FrameCount);
            }
            plaintext_bytes = plaintext_bytes
                .checked_add(u64::from(len))
                .filter(|n| *n <= limits.max_output)
                .ok_or(Error::OutputLimit)?;
        }
        let frame_len = usize::try_from(u64::from(len) + FRAME_OVERHEAD)
            .map_err(|_| Error::Incomplete)?;
        rest = rest.get(frame_len..).ok_or(Error::Incomplete)?;
        if is_final {
            if !rest.is_empty() {
                return Err(Error::Trailing);
            }
            return Ok(Plan {
                frame_size: header.frame_size,
                data_frames,
                output_bytes: plaintext_bytes,
            });
        }
        sequence = sequence.checked_add(1).ok_or(Error::Sequence)?;
    }
    Err(Error::MissingFinal)
}
