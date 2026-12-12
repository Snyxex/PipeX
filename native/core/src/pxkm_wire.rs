//! Structural PXKM envelope parsing. No KMS calls or authentication.
pub const HEADER_BYTES: usize = 28;
pub const IV_BYTES: usize = 12;
pub const TAG_BYTES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InputLimit,
    OutputLimit,
    KeyLimit,
    Header,
    Version,
    Incomplete,
    Length,
    LegacyDisabled,
    Binding,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_input: u64,
    pub max_output: u64,
    pub max_encrypted_key: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Envelope<'a> {
    pub encrypted_key: &'a [u8],
    pub iv: &'a [u8],
    pub ciphertext: &'a [u8],
    pub tag: &'a [u8],
    /// Present only in the versioned format. Not authenticated by parsing.
    pub aad_prefix: Option<&'a [u8]>,
}

fn read_u32(bytes: &[u8]) -> Result<u64, Error> {
    Ok(u64::from(u32::from_be_bytes(
        bytes.try_into().map_err(|_| Error::Incomplete)?,
    )))
}

fn check_key(len: u64, limits: Limits) -> Result<(), Error> {
    if len == 0 || len > limits.max_encrypted_key || len > u64::from(u32::MAX) {
        return Err(Error::KeyLimit);
    }
    Ok(())
}

/// Calculate versioned writer size before allocation.
pub fn encoded_size(plaintext: u64, encrypted_key: u64, limits: Limits) -> Result<u64, Error> {
    if plaintext > limits.max_input.max(limits.max_output) || plaintext > u64::from(u32::MAX) {
        return Err(Error::InputLimit);
    }
    check_key(encrypted_key, limits)?;
    let size = HEADER_BYTES as u64 + TAG_BYTES as u64 + encrypted_key + plaintext;
    if size > limits.max_output {
        return Err(Error::OutputLimit);
    }
    Ok(size)
}

/// Parse before invoking a KMS provider. Legacy requires explicit opt-in and
/// is forbidden when application associated data is present (even if empty).
pub fn parse(
    input: &[u8],
    limits: Limits,
    allow_legacy: bool,
    has_binding: bool,
) -> Result<Envelope<'_>, Error> {
    if input.len() as u64 > limits.max_input.max(limits.max_output) {
        return Err(Error::InputLimit);
    }
    let first = *input.first().ok_or(Error::Incomplete)?;
    if input.starts_with(b"PXKM") {
        if input.len() < HEADER_BYTES + 1 + TAG_BYTES {
            return Err(Error::Incomplete);
        }
        if input[4] != 1 {
            return Err(Error::Version);
        }
        if input[5..8] != [1, 0, 0] {
            return Err(Error::Header);
        }
        let key_len = read_u32(&input[8..12])?;
        let ciphertext_len = read_u32(&input[12..16])?;
        check_key(key_len, limits)?;
        let expected = HEADER_BYTES as u64 + key_len + ciphertext_len + TAG_BYTES as u64;
        if expected != input.len() as u64 {
            return Err(Error::Length);
        }
        if ciphertext_len > limits.max_output {
            return Err(Error::OutputLimit);
        }
        let key_end = HEADER_BYTES + key_len as usize;
        let tag_start = input.len() - TAG_BYTES;
        return Ok(Envelope {
            encrypted_key: &input[HEADER_BYTES..key_end],
            iv: &input[16..HEADER_BYTES],
            ciphertext: &input[key_end..tag_start],
            tag: &input[tag_start..],
            aad_prefix: Some(&input[..key_end]),
        });
    }
    if first == b'P' {
        return Err(Error::Header);
    }
    if !allow_legacy || has_binding {
        return Err(Error::LegacyDisabled);
    }
    let key_len = read_u32(input.get(..4).ok_or(Error::Incomplete)?)?;
    check_key(key_len, limits)?;
    let minimum = 4 + key_len + IV_BYTES as u64 + TAG_BYTES as u64;
    if minimum > input.len() as u64 {
        return Err(Error::Incomplete);
    }
    if input.len() as u64 - minimum > limits.max_output {
        return Err(Error::OutputLimit);
    }
    let key_end = 4 + key_len as usize;
    let iv_end = key_end + IV_BYTES;
    let tag_end = iv_end + TAG_BYTES;
    Ok(Envelope {
        encrypted_key: &input[4..key_end],
        iv: &input[key_end..iv_end],
        tag: &input[iv_end..tag_end],
        ciphertext: &input[tag_end..],
        aad_prefix: None,
    })
}
