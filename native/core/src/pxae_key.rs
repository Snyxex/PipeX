//! Key derivation and caller-data binding for framed PXAE wire version 1.
use crate::pxae_wire::{
    hkdf_info, Algorithm, Header, ASSOCIATED_DATA_DOMAIN, MAX_ASSOCIATED_DATA_BYTES,
};
use hkdf::Hkdf;
use sha2::{Digest, Sha256, Sha512};
use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidKey,
    InvalidSalt,
    Authentication,
    AssociatedDataLimit,
    Derivation,
}

/// Owned packet key. Avoid formatting or copying key material.
pub struct PacketKey(Zeroizing<[u8; 32]>);

impl AsRef<[u8; 32]> for PacketKey {
    fn as_ref(&self) -> &[u8; 32] {
        &self.0
    }
}

/// The enclosing reader validates its header and bounds before passing key_context.
pub fn derive_key(
    master: &[u8],
    header: &Header<'_>,
    configured_algorithm: Algorithm,
    key_context: Option<&[u8]>,
) -> Result<PacketKey, Error> {
    if master.len() != 32 {
        return Err(Error::InvalidKey);
    }
    if header.salt.len() != 16 {
        return Err(Error::InvalidSalt);
    }
    if key_context.is_some() && configured_algorithm != header.algorithm {
        return Err(Error::Authentication);
    }
    let (mut prk, hkdf) = Hkdf::<Sha256>::extract(Some(header.salt), master);
    prk.as_mut_slice().zeroize();
    let prefix = hkdf_info(header.algorithm);
    let mut key = PacketKey(Zeroizing::new([0; 32]));
    match key_context {
        None => hkdf.expand(prefix, key.0.as_mut_slice()),
        Some(bytes) => hkdf.expand_multi_info(
            &[prefix, &[0], &Sha512::digest(bytes)],
            key.0.as_mut_slice(),
        ),
    }
    .map_err(|_| Error::Derivation)?;
    Ok(key)
}

/// Snapshot optional caller data into the binding accepted by pxae_wire::frame_aad.
pub fn digest_associated_data(data: Option<&[u8]>) -> Result<Option<[u8; 64]>, Error> {
    let Some(bytes) = data else {
        return Ok(None);
    };
    if bytes.len() > MAX_ASSOCIATED_DATA_BYTES {
        return Err(Error::AssociatedDataLimit);
    }
    Ok(Some(
        Sha512::new()
            .chain_update(ASSOCIATED_DATA_DOMAIN)
            .chain_update(bytes)
            .finalize()
            .into(),
    ))
}
