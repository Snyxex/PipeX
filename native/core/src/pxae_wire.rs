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
    Binding,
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
    if frame_size == 0 || u64::from(frame_size) + FRAME_OVERHEAD > limits.max_frame_bytes {
        return Err(Error::FrameLimit);
    }
    Ok(Header {
        algorithm,
        frame_size,
        salt: &bytes[12..28],
        bytes,
    })
}

/// A borrowed, structurally validated frame. It is not authenticated.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame<'a> {
    pub sequence: u64,
    pub is_final: bool,
    pub header: &'a [u8],
    pub ciphertext: &'a [u8],
    pub tag: &'a [u8],
}

/// Parse one frame without copying. The caller must enforce aggregate limits
/// and final-frame ordering and authenticate all fields before using plaintext.
pub fn parse_frame(
    input: &[u8],
    expected_sequence: u64,
    frame_size: u32,
) -> Result<(Frame<'_>, &[u8]), Error> {
    let header = input.get(..FRAME_HEADER_BYTES).ok_or(Error::Incomplete)?;
    let sequence = u64::from_be_bytes(header[1..9].try_into().map_err(|_| Error::Incomplete)?);
    if sequence != expected_sequence {
        return Err(Error::Sequence);
    }
    let is_final = match header[0] {
        1 => false,
        2 => true,
        _ => return Err(Error::FrameType),
    };
    let len = u32::from_be_bytes(header[9..13].try_into().map_err(|_| Error::Incomplete)?);
    if is_final && len != 0 {
        return Err(Error::FrameType);
    }
    if len > frame_size {
        return Err(Error::FrameLimit);
    }
    let end = usize::try_from(u64::from(len) + FRAME_OVERHEAD).map_err(|_| Error::Incomplete)?;
    let packet = input.get(..end).ok_or(Error::Incomplete)?;
    let tag_offset = end - TAG_BYTES;
    Ok((
        Frame {
            sequence,
            is_final,
            header,
            ciphertext: &packet[FRAME_HEADER_BYTES..tag_offset],
            tag: &packet[tag_offset..],
        },
        &input[end..],
    ))
}

/// Derive the wire nonce from the frame sequence. Safe only with a fresh
/// per-packet derived key and a sequence that never repeats under that key.
pub fn nonce(sequence: u64) -> [u8; 12] {
    let mut bytes = [0; 12];
    bytes[4..].copy_from_slice(&sequence.to_be_bytes());
    bytes
}

/// Exact HKDF info prefix for the existing algorithm. For keyContext the
/// caller must append NUL and the SHA-512 digest of the enclosing header.
pub fn hkdf_info(algorithm: Algorithm) -> &'static [u8] {
    match algorithm {
        Algorithm::Aes256Gcm => b"PipeX AEAD framed v1:aes-256-gcm",
        Algorithm::ChaCha20Poly1305 => b"PipeX AEAD framed v1:chacha20-poly1305",
    }
}

pub const ASSOCIATED_DATA_DOMAIN: &[u8] = b"PipeX associated data v1\0";
pub const MAX_ASSOCIATED_DATA_BYTES: usize = 65536;

/// Fixed-size AAD storage. The optional binding must already be computed
/// using the reference domain-separated SHA-512 algorithm.
pub struct FrameAad {
    bytes: [u8; 105],
    len: usize,
}

impl AsRef<[u8]> for FrameAad {
    fn as_ref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

pub fn frame_aad(
    global_header: &[u8],
    binding: Option<&[u8]>,
    frame_header: &[u8],
) -> Result<FrameAad, Error> {
    if global_header.len() != HEADER_BYTES || frame_header.len() != FRAME_HEADER_BYTES {
        return Err(Error::Header);
    }
    let mut bytes = [0; 105];
    bytes[..HEADER_BYTES].copy_from_slice(global_header);
    let mut offset = HEADER_BYTES;
    if let Some(binding) = binding {
        if binding.len() != 64 {
            return Err(Error::Binding);
        }
        bytes[offset..offset + 64].copy_from_slice(binding);
        offset += 64;
    }
    bytes[offset..offset + FRAME_HEADER_BYTES].copy_from_slice(frame_header);
    Ok(FrameAad {
        bytes,
        len: offset + FRAME_HEADER_BYTES,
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
            frame_header[1..9]
                .try_into()
                .map_err(|_| Error::Incomplete)?,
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
            frame_header[9..13]
                .try_into()
                .map_err(|_| Error::Incomplete)?,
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
        let frame_len =
            usize::try_from(u64::from(len) + FRAME_OVERHEAD).map_err(|_| Error::Incomplete)?;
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
