use pipex_core::frame_limits::Error as FrameError;
use pipex_core::manifest::{decode, encode, Error};

const LEGACY: &[u8] = b"\xde\x00\x03\xa9__pipex_v\x01\xa7plugins\x90\xa2ts\x00";
const PREFIX: &[u8] = b"\x83\xa9__pipex_v\x01\xa7plugins\x90\xa2ts";

fn with_timestamp(bytes: &[u8]) -> Vec<u8> {
    [PREFIX, bytes].concat()
}

#[test]
fn legacy_header_and_reordered_fields() {
    let legacy = decode(LEGACY, 128).unwrap();
    assert_eq!(legacy.timestamp_ms, 0);
    assert!(legacy.plugins.is_empty());

    let reordered = b"\x83\xa2ts\x07\xa7plugins\x91\xa3a@1\xa9__pipex_v\x01";
    let manifest = decode(reordered, 128).unwrap();
    assert_eq!(manifest.timestamp_ms, 7);
    assert_eq!(manifest.plugins, vec!["a@1"]);
}

#[test]
fn numeric_timestamp_boundaries() {
    let current = with_timestamp(&[0xcb, 0x42, 0x79, 0x8d, 0x4e, 0xa5, 0x10, 0x00, 0x00]);
    assert_eq!(
        decode(&current, 128).unwrap().timestamp_ms,
        f64::from_bits(0x42798d4ea5100000) as u64
    );
    for value in [0.0_f64, 4_294_967_296.0, 9_007_199_254_740_991.0] {
        let bytes = with_timestamp(&[&[0xcb][..], &value.to_be_bytes()].concat());
        assert_eq!(decode(&bytes, 128).unwrap().timestamp_ms, value as u64);
    }
    for value in [
        -1.0_f64,
        0.5,
        f64::NAN,
        f64::INFINITY,
        9_007_199_254_740_992.0,
    ] {
        let bytes = with_timestamp(&[&[0xcb][..], &value.to_be_bytes()].concat());
        assert_eq!(decode(&bytes, 128), Err(Error::Shape));
    }
    assert_eq!(
        decode(&with_timestamp(&[0xcf, 0, 0, 0, 0, 0, 0, 0, 1]), 128),
        Err(Error::Unsupported)
    );
}

#[test]
fn bounded_frames_and_restricted_shape() {
    assert_eq!(decode(LEGACY, 1), Err(Error::Frame(FrameError::Size)));
    for end in 1..LEGACY.len() {
        assert_eq!(
            decode(&LEGACY[..end], 128),
            Err(Error::Frame(FrameError::Incomplete))
        );
    }
    assert_eq!(
        decode(&[LEGACY, &[0x01]].concat(), 128),
        Err(Error::Frame(FrameError::Count))
    );
    let duplicate = b"\x83\xa9__pipex_v\x01\xa9__pipex_v\x01\xa2ts\x00";
    assert_eq!(decode(duplicate, 128), Err(Error::Unsupported));
    let extra = b"\x84\xa9__pipex_v\x01\xa7plugins\x90\xa2ts\x00\xa1x\xc3";
    assert_eq!(decode(extra, 128), Err(Error::Unsupported));
}

#[test]
fn plugin_length_uses_utf16_code_units() {
    fn header_with_plugin(s: &str) -> Vec<u8> {
        let len = (s.len() as u16).to_be_bytes();
        [
            &b"\x83\xa9__pipex_v\x01\xa7plugins\x91\xda"[..],
            &len,
            s.as_bytes(),
            b"\xa2ts\x00",
        ]
        .concat()
    }
    let accepted = "😀".repeat(128);
    let rejected = "😀".repeat(129);
    let bytes = header_with_plugin(&accepted);
    assert_eq!(
        decode(&bytes, 4096).unwrap().plugins,
        vec![accepted.as_str()]
    );
    assert_eq!(
        decode(&header_with_plugin(&rejected), 4096),
        Err(Error::Shape)
    );
}

#[test]
fn encoder_matches_legacy_header_and_numeric_vectors() {
    assert_eq!(encode(&[], 0, 27).unwrap(), LEGACY);
    for (timestamp, suffix) in [
        (127, vec![0x7f]),
        (128, vec![0xcc, 0x80]),
        (256, vec![0xcd, 0x01, 0x00]),
        (65536, vec![0xce, 0x00, 0x01, 0x00, 0x00]),
        (4294967296, vec![0xcb, 0x41, 0xf0, 0, 0, 0, 0, 0, 0]),
    ] {
        let bytes = encode(&[], timestamp, 128).unwrap();
        assert_eq!(&bytes[26..], suffix.as_slice());
        assert_eq!(decode(&bytes, 128).unwrap().timestamp_ms, timestamp);
    }
}

#[test]
fn encoder_round_trips_array_and_string_size_boundaries() {
    for count in [0, 15, 16, 256] {
        let plugins = vec!["x"; count];
        let bytes = encode(&plugins, 9_007_199_254_740_991, 4096).unwrap();
        let decoded = decode(&bytes, 4096).unwrap();
        assert_eq!(decoded.plugins, plugins);
        assert_eq!(decoded.timestamp_ms, 9_007_199_254_740_991);
        assert_eq!(
            encode(&plugins, decoded.timestamp_ms, bytes.len() as u64 - 1),
            Err(Error::Frame(FrameError::Size))
        );
        assert_eq!(
            encode(&plugins, decoded.timestamp_ms, bytes.len() as u64).unwrap(),
            bytes
        );
    }
    for n in [0, 31, 32, 255, 256] {
        let plugin = "x".repeat(n);
        let bytes = encode(&[&plugin], 0, 4096).unwrap();
        assert_eq!(decode(&bytes, 4096).unwrap().plugins, vec![plugin.as_str()]);
    }
    let unicode = "😀".repeat(128);
    let bytes = encode(&[&unicode], 0, 4096).unwrap();
    assert_eq!(
        decode(&bytes, 4096).unwrap().plugins,
        vec![unicode.as_str()]
    );
}

#[test]
fn encoder_rejects_invalid_shape_and_output_budget() {
    assert_eq!(encode(&[], 0, 26), Err(Error::Frame(FrameError::Size)));
    assert_eq!(encode(&[], 9_007_199_254_740_992, 128), Err(Error::Shape));
    assert_eq!(encode(&["x"; 257], 0, 4096), Err(Error::Shape));
    assert_eq!(encode(&[&"😀".repeat(129)], 0, 4096), Err(Error::Shape));
}
