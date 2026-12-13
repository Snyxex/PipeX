use pipex_core::pxae_key::{derive_key, digest_associated_data, Error};
use pipex_core::pxae_wire::{frame_aad, parse_frame, parse_header, Algorithm, Header, Limits};
use pipex_core::pxkq_wire::Suite;

const VECTORS: &str = include_str!("../../../test/fixtures/pxae-key-aad.txt");
const LIMITS: Limits = Limits {
    max_input: 512,
    max_output: 512,
    max_frame_bytes: 64,
    max_frames: 2,
};

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn context(profile: &str) -> Option<Vec<u8>> {
    let suite = match profile {
        "absent" => return None,
        "empty" => return Some(Vec::new()),
        "suite1" => Suite::MlKem768,
        "suite2" => Suite::XWing,
        "suite3" => Suite::MlKem512,
        "suite4" => Suite::MlKem1024,
        _ => panic!("unknown fixture profile"),
    };
    let mut bytes = suite.prefix().to_vec();
    bytes.resize(suite.header_bytes(), suite as u8);
    Some(bytes)
}

#[test]
fn matches_sdk_packet_keys_bindings_and_both_frame_headers() {
    let master: Vec<_> = (0..32).collect();
    let mut count = 0;
    for line in VECTORS.lines().skip(1) {
        let fields: Vec<_> = line.split('|').collect();
        let [algorithm, profile, aad, expected_key, expected_binding, data_aad, final_aad, packet] =
            fields[..]
        else {
            panic!("invalid fixture")
        };
        let packet = unhex(packet);
        let header = parse_header(&packet, LIMITS).unwrap();
        let configured = match algorithm {
            "aes-256-gcm" => Algorithm::Aes256Gcm,
            "chacha20-poly1305" => Algorithm::ChaCha20Poly1305,
            _ => panic!("unknown fixture algorithm"),
        };
        let context = context(profile);
        let key = derive_key(&master, &header, configured, context.as_deref()).unwrap();
        assert!(key.as_ref().as_slice() == unhex(expected_key));
        let raw = match aad {
            "absent" => None,
            "empty" => Some(vec![]),
            "binary" => Some(vec![0, 255, 65]),
            "max" => Some(vec![165; 65536]),
            _ => panic!("unknown fixture AAD"),
        };
        let binding = digest_associated_data(raw.as_deref()).unwrap();
        assert_eq!(
            binding.as_ref().map(|b| b.as_slice()),
            (expected_binding != "-")
                .then(|| unhex(expected_binding))
                .as_deref()
        );
        let mut rest = &packet[header.bytes.len()..];
        for (seq, expected) in [data_aad, final_aad].into_iter().enumerate() {
            let (frame, tail) = parse_frame(rest, seq as u64, header.frame_size).unwrap();
            let aad = frame_aad(
                header.bytes,
                binding.as_ref().map(|b| b.as_slice()),
                frame.header,
            )
            .unwrap();
            assert_eq!(aad.as_ref(), unhex(expected));
            rest = tail;
        }
        assert!(rest.is_empty());
        count += 1;
    }
    assert_eq!(count, 7);
}

#[test]
fn rejects_bad_lengths_and_context_algorithm_mismatch() {
    let packet = unhex(
        VECTORS
            .lines()
            .nth(1)
            .unwrap()
            .split('|')
            .next_back()
            .unwrap(),
    );
    let header = parse_header(&packet, LIMITS).unwrap();
    let other = Algorithm::ChaCha20Poly1305;
    for length in [0, 31, 33] {
        assert!(matches!(
            derive_key(&vec![0; length], &header, other, None),
            Err(Error::InvalidKey)
        ));
    }
    assert!(derive_key(&[0; 32], &header, other, None).is_ok());
    assert!(matches!(
        derive_key(&[0; 32], &header, other, Some(&[])),
        Err(Error::Authentication)
    ));
    assert!(matches!(
        derive_key(
            &[0; 32],
            &Header {
                salt: &[0; 15],
                ..header
            },
            other,
            None
        ),
        Err(Error::InvalidSalt)
    ));
    assert_eq!(
        digest_associated_data(Some(&vec![0; 65537])),
        Err(Error::AssociatedDataLimit)
    );
}
