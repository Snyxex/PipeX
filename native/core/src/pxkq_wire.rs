//! Structural PXKQ v1 envelope handling; no KEM or AEAD authentication.
use crate::pxae_wire;

pub const PREFIX_BYTES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Suite {
    MlKem768 = 1,
    XWing = 2,
    MlKem512 = 3,
    MlKem1024 = 4,
}

impl Suite {
    pub fn ciphertext_bytes(self) -> usize {
        match self {
            Self::MlKem768 => 1088,
            Self::XWing => 1120,
            Self::MlKem512 => 768,
            Self::MlKem1024 => 1568,
        }
    }

    pub fn header_bytes(self) -> usize {
        PREFIX_BYTES + self.ciphertext_bytes()
    }

    pub fn prefix(self) -> [u8; PREFIX_BYTES] {
        [b'P', b'X', b'K', b'Q', 1, self as u8]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InputLimit,
    OutputLimit,
    Incomplete,
    Header,
    Version,
    SuiteMismatch,
    InnerAlgorithm,
    Inner(pxae_wire::Error),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Envelope<'a> {
    pub suite: Suite,
    /// Full header, required as keyContext for inner HKDF derivation.
    pub header: &'a [u8],
    pub kem_ciphertext: &'a [u8],
    pub framed_payload: &'a [u8],
}

/// Parse the configured suite's fixed-length envelope without allocation.
/// Structural checks must never substitute for KEM and AEAD verification.
pub fn parse(
    input: &[u8],
    expected_suite: Suite,
    limits: pxae_wire::Limits,
) -> Result<Envelope<'_>, Error> {
    if input.len() as u64 > limits.max_input.max(limits.max_output) {
        return Err(Error::InputLimit);
    }
    let prefix = input.get(..PREFIX_BYTES).ok_or(Error::Incomplete)?;
    if &prefix[..4] != b"PXKQ" {
        return Err(Error::Header);
    }
    if prefix[4] != 1 {
        return Err(Error::Version);
    }
    if prefix[5] != expected_suite as u8 {
        return Err(Error::SuiteMismatch);
    }
    let header = input
        .get(..expected_suite.header_bytes())
        .ok_or(Error::Incomplete)?;
    let framed_payload = &input[header.len()..];
    let inner = pxae_wire::parse_header(framed_payload, limits).map_err(Error::Inner)?;
    if inner.algorithm != pxae_wire::Algorithm::Aes256Gcm {
        return Err(Error::InnerAlgorithm);
    }
    pxae_wire::scan(framed_payload, limits).map_err(Error::Inner)?;
    Ok(Envelope {
        suite: expected_suite,
        header,
        kem_ciphertext: &header[PREFIX_BYTES..],
        framed_payload,
    })
}

/// Match the reference writer: reserve outer header bytes before planning PXAE.
pub fn encoded_size(
    plaintext_bytes: u64,
    suite: Suite,
    frame_size: Option<u32>,
    limits: pxae_wire::Limits,
) -> Result<u64, Error> {
    let outer = suite.header_bytes() as u64;
    let remaining = limits
        .max_output
        .checked_sub(outer)
        .filter(|n| *n > 0)
        .ok_or(Error::OutputLimit)?;
    let inner_limits = pxae_wire::Limits {
        max_output: remaining,
        ..limits
    };
    let plan = pxae_wire::plan(plaintext_bytes, frame_size, inner_limits).map_err(Error::Inner)?;
    outer
        .checked_add(plan.output_bytes)
        .ok_or(Error::OutputLimit)
}
