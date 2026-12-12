use pipex_core::pxae_wire::{self, Limits};
use pipex_core::pxkq_wire::{encoded_size, parse, Error, Suite};

fn limits() -> Limits {
    Limits {
        max_input: 8192,
        max_output: 8192,
        max_frame_bytes: 128,
        max_frames: 8,
    }
}

fn packets() -> impl Iterator<Item = (Suite, Vec<u8>)> {
    include_str!("../../../test/fixtures/pxkq-wire.txt")
        .lines()
        .map(|line| {
            let (name, hex) = line.split_once(' ').unwrap();
            let suite = match name {
                "ML-KEM-768" => Suite::MlKem768,
                "MLKEM768-X25519" => Suite::XWing,
                _ => panic!("unexpected fixture"),
            };
            let bytes = hex
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect();
            (suite, bytes)
        })
}

// Synthetic structural packet, not valid KEM or AEAD ciphertext.
fn synthetic(suite: Suite) -> Vec<u8> {
    let mut bytes = suite.prefix().to_vec();
    bytes.resize(suite.header_bytes(), 0);
    bytes.extend_from_slice(b"PXAE\x01\x01\x00\x00");
    bytes.extend_from_slice(&16u32.to_be_bytes());
    bytes.extend_from_slice(&[0; 16]);
    bytes.push(2);
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&[0; 16]);
    bytes
}

#[test]
fn suite_ids_and_lengths_match_reference() {
    for (suite, id, len) in [
        (Suite::MlKem768, 1, 1088),
        (Suite::XWing, 2, 1120),
        (Suite::MlKem512, 3, 768),
        (Suite::MlKem1024, 4, 1568),
    ] {
        assert_eq!(suite.prefix(), [b'P', b'X', b'K', b'Q', 1, id]);
        assert_eq!(suite.ciphertext_bytes(), len);
        let bytes = synthetic(suite);
        let parsed = parse(&bytes, suite, limits()).unwrap();
        assert_eq!(parsed.kem_ciphertext.len(), len);
        assert_eq!(parsed.header.len(), len + 6);
        assert_eq!(parsed.header.as_ptr(), bytes.as_ptr());
        assert_eq!(parsed.framed_payload.len(), 57);
        assert_eq!(
            encoded_size(0, suite, Some(16), limits()),
            Ok(bytes.len() as u64)
        );
    }
}

#[test]
fn published_packets_preserve_envelope_and_inner_frames() {
    for (suite, bytes) in packets() {
        let parsed = parse(&bytes, suite, limits()).unwrap();
        let inner = pxae_wire::scan(parsed.framed_payload, limits()).unwrap();
        assert_eq!(inner.data_frames, 3);
        assert_eq!(inner.output_bytes, 36);
        assert_eq!(
            encoded_size(36, suite, Some(16), limits()),
            Ok(bytes.len() as u64)
        );
    }
}

#[test]
fn rejects_truncated_and_mismatched_envelopes() {
    for (suite, bytes) in packets() {
        for end in 0..bytes.len() {
            assert!(parse(&bytes[..end], suite, limits()).is_err());
        }
        let wrong = if suite == Suite::MlKem768 {
            Suite::XWing
        } else {
            Suite::MlKem768
        };
        assert_eq!(parse(&bytes, wrong, limits()), Err(Error::SuiteMismatch));
        let mut modified = bytes.clone();
        modified[4] = 2;
        assert_eq!(parse(&modified, suite, limits()), Err(Error::Version));
        modified[4] = 1;
        modified[suite.header_bytes() + 5] = 2;
        assert_eq!(
            parse(&modified, suite, limits()),
            Err(Error::InnerAlgorithm)
        );
        let mut trailing = bytes;
        trailing.push(0);
        assert_eq!(
            parse(&trailing, suite, limits()),
            Err(Error::Inner(pxae_wire::Error::Trailing))
        );
    }
}

#[test]
fn outer_and_inner_budgets_are_enforced() {
    let suite = Suite::MlKem512;
    let bytes = synthetic(suite);
    let len = bytes.len() as u64;
    let bounded = Limits {
        max_input: len,
        max_output: len,
        ..limits()
    };
    assert_eq!(encoded_size(0, suite, None, bounded), Ok(len));
    assert_eq!(
        encoded_size(
            0,
            suite,
            None,
            Limits {
                max_output: len - 1,
                ..bounded
            }
        ),
        Err(Error::Inner(pxae_wire::Error::OutputLimit))
    );
    assert_eq!(
        encoded_size(
            0,
            suite,
            None,
            Limits {
                max_output: 6,
                ..bounded
            }
        ),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        parse(
            &bytes,
            suite,
            Limits {
                max_input: len - 1,
                max_output: 0,
                ..bounded
            }
        ),
        Err(Error::InputLimit)
    );
}

#[test]
fn structural_success_is_not_authentication() {
    for (suite, mut bytes) in packets() {
        bytes[6] ^= 1;
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        assert!(parse(&bytes, suite, limits()).is_ok());
    }
}
