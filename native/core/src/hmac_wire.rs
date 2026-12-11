//! Internal HMAC wire framing, independent of the cryptographic provider.
//!
//! This module does not compute or authenticate HMAC itself. Callers must use
//! a reviewed provider's HMAC and constant-time verification functions. It is
//! not a production plugin or a public authentication API.
use crate::pipeline::Limits;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Sha256,
    Sha512,
}

impl Algorithm {
    pub fn tag_len(self) -> usize {
        match self {
            Self::Sha256 => 32,
            Self::Sha512 => 64,
        }
    }
}

pub enum Tag {
    Sha256([u8; 32]),
    Sha512([u8; 64]),
}

impl Tag {
    fn bytes(&self, algorithm: Algorithm) -> Result<&[u8], Error> {
        match (self, algorithm) {
            (Self::Sha256(tag), Algorithm::Sha256) => Ok(tag),
            (Self::Sha512(tag), Algorithm::Sha512) => Ok(tag),
            _ => Err(Error::Provider),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InputLimit,
    OutputLimit,
    Truncated,
    Authentication,
    Provider,
    Allocation,
}

fn check_input(len: usize, limits: Limits) -> Result<(), Error> {
    // Match pluginInputLimit, rather than the external pipeline input limit.
    if len as u64 > limits.max_input.max(limits.max_output) {
        return Err(Error::InputLimit);
    }
    Ok(())
}

fn check_output(len: usize, limits: Limits) -> Result<(), Error> {
    limits.check_output(len).map_err(|_| Error::OutputLimit)
}

/// Append the tag computed by a trusted HMAC provider. Validate budgets before
/// invoking the provider or allocating the tagged output.
pub fn sign_with(
    input: &[u8],
    algorithm: Algorithm,
    limits: Limits,
    compute: impl FnOnce(&[u8]) -> Result<Tag, Error>,
) -> Result<Vec<u8>, Error> {
    check_input(input.len(), limits)?;
    let len = input
        .len()
        .checked_add(algorithm.tag_len())
        .ok_or(Error::OutputLimit)?;
    check_output(len, limits)?;
    let tag = compute(input)?;
    let bytes = tag.bytes(algorithm)?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(len)
        .map_err(|_| Error::Allocation)?;
    output.extend_from_slice(input);
    output.extend_from_slice(bytes);
    Ok(output)
}

/// Return borrowed plaintext only after the trusted provider has successfully
/// authenticated the complete payload and tag. The callback MUST perform
/// constant-time HMAC verification; ordinary equality is not sufficient.
/// This function is not a streaming verifier and must not be used with an
/// untrusted or caller-configurable verification callback.
pub fn verify_with(
    input: &[u8],
    algorithm: Algorithm,
    limits: Limits,
    verify: impl FnOnce(&[u8], &[u8]) -> Result<(), Error>,
) -> Result<&[u8], Error> {
    check_input(input.len(), limits)?;
    let len = input
        .len()
        .checked_sub(algorithm.tag_len())
        .ok_or(Error::Truncated)?;
    check_output(len, limits)?;
    let (payload, tag) = input.split_at(len);
    verify(payload, tag)?;
    Ok(payload)
}
