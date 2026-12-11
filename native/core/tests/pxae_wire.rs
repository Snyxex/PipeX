use pipex_core::pxae_wire::{parse_header, plan, scan, Algorithm, Error, Limits};

fn limits() -> Limits {
    Limits {
        max_input: 4096,
        max_output: 4096,
        max_frame_bytes: 128,
        max_frames: 8,
    }
}

fn packets() -> impl Iterator<Item = (Algorithm, Vec<u8>)> {
    include_str!("../../../test/fixtures/pxae-wire.txt")
        .lines()
        .map(|line| {
            let (name, hex) = line.split_once(' ').unwrap();
            let algorithm = match name {
                "aes-256-gcm" => Algorithm::Aes256Gcm,
                "chacha20-poly1305" => Algorithm::ChaCha20Poly1305,
                _ => panic!("unexpected fixture"),
            };
            let bytes = hex
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect();
            (algorithm, bytes)
        })
}

#[test]
fn published_packets_preserve_wire_structure() {
    for (algorithm, bytes) in packets() {
        let header = parse_header(&bytes, limits()).unwrap();
        assert_eq!(header.algorithm, algorithm);
        assert_eq!(header.frame_size, 16);
        assert_eq!(header.salt.len(), 16);
        let parsed = scan(&bytes, limits()).unwrap();
        assert_eq!(parsed.data_frames, 3);
        assert_eq!(parsed.output_bytes, 36);
        assert_eq!(plan(36, Some(16), limits()).unwrap().output_bytes, bytes.len() as u64);
    }
}

#[test]
fn sizing_handles_empty_exact_and_partial_frames() {
    for (size, count, encoded) in [(0, 0, 57), (1, 1, 87), (16, 1, 102), (17, 2, 132)] {
        let p = plan(size, Some(16), limits()).unwrap();
        assert_eq!(p.data_frames, count);
        assert_eq!(p.output_bytes, encoded);
    }
    assert_eq!(plan(0, Some(0), limits()), Err(Error::FrameLimit));
    assert_eq!(plan(17, Some(16), Limits { max_frames: 1, ..limits() }), Err(Error::FrameCount));
    assert_eq!(plan(0, None, Limits { max_output: 56, ..limits() }), Err(Error::OutputLimit));
    let huge = Limits {
        max_input: u64::MAX,
        max_output: u64::MAX,
        max_frame_bytes: 128,
        max_frames: u64::MAX,
    };
    assert_eq!(plan(u64::MAX, Some(1), huge), Err(Error::OutputLimit));
}

#[test]
fn rejects_truncation_trailing_bytes_and_bad_sequence() {
    for (_, bytes) in packets() {
        for end in 0..bytes.len() {
            assert!(scan(&bytes[..end], limits()).is_err(), "accepted prefix {end}");
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert_eq!(scan(&trailing, limits()), Err(Error::Trailing));
        let mut sequence = bytes.clone();
        sequence[36] ^= 1;
        assert_eq!(scan(&sequence, limits()), Err(Error::Sequence));
        let mut bad_type = bytes.clone();
        bad_type[28] = 3;
        assert_eq!(scan(&bad_type, limits()), Err(Error::FrameType));
    }
}

#[test]
fn enforces_frame_and_aggregate_limits() {
    for (_, bytes) in packets() {
        let mut oversized = bytes.clone();
        oversized[37..41].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(scan(&oversized, limits()), Err(Error::FrameLimit));
        assert_eq!(scan(&bytes, Limits { max_frames: 2, ..limits() }), Err(Error::FrameCount));
        assert_eq!(scan(&bytes, Limits { max_output: 35, ..limits() }), Err(Error::OutputLimit));
        assert_eq!(scan(&bytes, Limits { max_input: 1, max_output: 1, ..limits() }), Err(Error::InputLimit));
    }
}

#[test]
fn structural_success_does_not_authenticate_ciphertext() {
    for (_, mut bytes) in packets() {
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        // A modified authentication tag is structurally valid but MUST fail AEAD.
        assert!(scan(&bytes, limits()).is_ok());
    }
}
