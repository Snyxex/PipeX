//! Internal RustCrypto provider for the bounded PipeX HMAC wire format.
use crate::hmac_wire::{self, Algorithm, Error, Tag};
use crate::pipeline::Limits;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256, Sha512};

pub fn sha256(input: &[u8]) -> [u8; 32] {
    Sha256::digest(input).into()
}

pub fn sha512(input: &[u8]) -> [u8; 64] {
    Sha512::digest(input).into()
}

/// Accept the exact UTF-8 bytes from the SDK, including JS surrogate
/// replacement semantics. The SDK validates the minimum UTF-16 key length.
pub fn sign(
    input: &[u8],
    key: &[u8],
    algorithm: Algorithm,
    limits: Limits,
) -> Result<Vec<u8>, Error> {
    hmac_wire::sign_with(input, algorithm, limits, |payload| match algorithm {
        Algorithm::Sha256 => {
            let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| Error::Provider)?;
            mac.update(payload);
            Ok(Tag::Sha256(mac.finalize().into_bytes().into()))
        }
        Algorithm::Sha512 => {
            let mut mac = Hmac::<Sha512>::new_from_slice(key).map_err(|_| Error::Provider)?;
            mac.update(payload);
            Ok(Tag::Sha512(mac.finalize().into_bytes().into()))
        }
    })
}

/// Use the MAC provider's verification API, never ordinary tag equality.
/// No authenticated payload is returned on failure.
pub fn verify<'a>(
    input: &'a [u8],
    key: &[u8],
    algorithm: Algorithm,
    limits: Limits,
) -> Result<&'a [u8], Error> {
    hmac_wire::verify_with(input, algorithm, limits, |payload, tag| match algorithm {
        Algorithm::Sha256 => {
            let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| Error::Provider)?;
            mac.update(payload);
            mac.verify_slice(tag).map_err(|_| Error::Authentication)
        }
        Algorithm::Sha512 => {
            let mut mac = Hmac::<Sha512>::new_from_slice(key).map_err(|_| Error::Provider)?;
            mac.update(payload);
            mac.verify_slice(tag).map_err(|_| Error::Authentication)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(value: &str) -> Vec<u8> {
        assert_eq!(value.len() % 2, 0);
        (0..value.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&value[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn known_sha2_digests() {
        assert_eq!(
            sha256(b"abc").as_slice(),
            unhex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            sha512(b"abc").as_slice(),
            unhex(concat!(
                "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a",
                "2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
            ))
        );
    }

    #[test]
    fn existing_sdk_hmac_vectors() {
        let limits = Limits {
            max_input: 1024,
            max_output: 1024,
        };
        let mut count = 0;
        for line in include_str!("../../../test/fixtures/hmac-migration.txt").lines() {
            let fields: Vec<_> = line.split('|').collect();
            assert_eq!(fields.len(), 5);
            let algorithm = match fields[1] {
                "sha256" => Algorithm::Sha256,
                "sha512" => Algorithm::Sha512,
                _ => panic!("invalid fixture algorithm"),
            };
            let key = unhex(fields[2]);
            let input = unhex(fields[3]);
            let tag = unhex(fields[4]);
            let mut expected = input.clone();
            expected.extend_from_slice(&tag);
            let mut packet = sign(&input, &key, algorithm, limits).unwrap();
            assert_eq!(packet, expected, "{}", fields[0]);
            assert_eq!(verify(&expected, &key, algorithm, limits).unwrap(), input);
            assert!(verify(&expected[..expected.len() - 1], &key, algorithm, limits).is_err());
            assert_eq!(
                verify(&tag[..tag.len() - 1], &key, algorithm, limits),
                Err(Error::Truncated)
            );
            assert_eq!(
                verify(&packet, b"wrong key", algorithm, limits),
                Err(Error::Authentication)
            );
            let last = packet.len() - 1;
            packet[last] ^= 1;
            assert_eq!(
                verify(&packet, &key, algorithm, limits),
                Err(Error::Authentication)
            );
            count += 1;
        }
        assert_eq!(count, 8);
    }

    #[test]
    fn budgets_and_truncation() {
        let key = b"0123456789abcdef";
        let limits = Limits {
            max_input: 64,
            max_output: 32,
        };
        assert_eq!(
            sign(b"x", key, Algorithm::Sha256, limits),
            Err(Error::OutputLimit)
        );
        assert_eq!(
            verify(&[0; 31], key, Algorithm::Sha256, limits),
            Err(Error::Truncated)
        );
        assert_eq!(
            verify(&[0; 65], key, Algorithm::Sha256, limits),
            Err(Error::InputLimit)
        );
    }
}
