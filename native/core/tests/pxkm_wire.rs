use pipex_core::pxkm_wire::{encoded_size, parse, Error, Limits};

fn limits() -> Limits {
    Limits {
        max_input: 128,
        max_output: 128,
        max_encrypted_key: 8,
    }
}

// Synthetic structural fixture, not authenticated ciphertext.
fn packet() -> Vec<u8> {
    let mut bytes = b"PXKM\x01\x01\x00\x00".to_vec();
    bytes.extend_from_slice(&3u32.to_be_bytes());
    bytes.extend_from_slice(&4u32.to_be_bytes());
    bytes.extend_from_slice(&[0x11; 12]);
    bytes.extend_from_slice(b"key");
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&[0x22; 16]);
    bytes
}

#[test]
fn versioned_packet_borrows_exact_fields() {
    let bytes = packet();
    let envelope = parse(&bytes, limits(), false, true).unwrap();
    assert_eq!(envelope.encrypted_key, b"key");
    assert_eq!(envelope.iv, &[0x11; 12]);
    assert_eq!(envelope.ciphertext, b"data");
    assert_eq!(envelope.tag, &[0x22; 16]);
    assert_eq!(envelope.aad_prefix, Some(&bytes[..31]));
    assert_eq!(envelope.encrypted_key.as_ptr(), bytes[28..].as_ptr());
    assert_eq!(encoded_size(4, 3, limits()), Ok(bytes.len() as u64));
}

#[test]
fn rejects_truncated_and_trailing_envelopes() {
    let bytes = packet();
    for end in 0..bytes.len() {
        assert!(parse(&bytes[..end], limits(), true, false).is_err());
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert_eq!(parse(&trailing, limits(), false, false), Err(Error::Length));
}

#[test]
fn rejects_header_and_declared_length_changes() {
    for (offset, value, expected) in [
        (4, 2, Error::Version),
        (5, 2, Error::Header),
        (6, 1, Error::Header),
        (11, 0, Error::KeyLimit),
        (8, 255, Error::KeyLimit),
        (15, 5, Error::Length),
    ] {
        let mut bytes = packet();
        bytes[offset] = value;
        assert_eq!(parse(&bytes, limits(), true, false), Err(expected));
    }
}

#[test]
fn legacy_requires_explicit_unbound_policy() {
    let mut bytes = 3u32.to_be_bytes().to_vec();
    bytes.extend_from_slice(b"key");
    bytes.extend_from_slice(&[0x11; 12]);
    bytes.extend_from_slice(&[0x22; 16]);
    bytes.extend_from_slice(b"data");
    assert_eq!(
        parse(&bytes, limits(), false, false),
        Err(Error::LegacyDisabled)
    );
    assert_eq!(
        parse(&bytes, limits(), true, true),
        Err(Error::LegacyDisabled)
    );
    let envelope = parse(&bytes, limits(), true, false).unwrap();
    assert_eq!(envelope.encrypted_key, b"key");
    assert_eq!(envelope.iv, &[0x11; 12]);
    assert_eq!(envelope.tag, &[0x22; 16]);
    assert_eq!(envelope.ciphertext, b"data");
    assert_eq!(envelope.aad_prefix, None);
    assert_eq!(parse(b"PXK", limits(), true, false), Err(Error::Header));
}

#[test]
fn exact_budgets_and_format_bounds() {
    let bytes = packet();
    let bounded = Limits {
        max_input: bytes.len() as u64,
        max_output: 4,
        max_encrypted_key: 3,
    };
    assert!(parse(&bytes, bounded, false, false).is_ok());
    assert_eq!(
        parse(
            &bytes,
            Limits {
                max_output: 3,
                ..bounded
            },
            false,
            false
        ),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        parse(
            &bytes,
            Limits {
                max_input: 50,
                ..bounded
            },
            false,
            false
        ),
        Err(Error::InputLimit)
    );
    assert_eq!(
        parse(
            &bytes,
            Limits {
                max_encrypted_key: 2,
                ..bounded
            },
            false,
            false
        ),
        Err(Error::KeyLimit)
    );
    assert_eq!(
        encoded_size(
            4,
            3,
            Limits {
                max_output: 50,
                ..limits()
            }
        ),
        Err(Error::OutputLimit)
    );
    assert_eq!(encoded_size(0, 0, limits()), Err(Error::KeyLimit));
    assert_eq!(encoded_size(u64::MAX, 1, limits()), Err(Error::InputLimit));
}

#[test]
fn structural_parser_does_not_authenticate_tag() {
    let mut bytes = packet();
    let end = bytes.len() - 1;
    bytes[end] ^= 1;
    assert!(parse(&bytes, limits(), false, false).is_ok());
}
