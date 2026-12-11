use pipex_core::compression_wire::{decode, encode, BoundedOutput, Codec, Error, Provider};
use pipex_core::pipeline::Limits;
use std::io::Write;

fn limits(input: u64, output: u64) -> Limits {
    Limits {
        max_input: input,
        max_output: output,
    }
}

// These are synthetic providers for the framing tests, not actual codecs.
struct Echo;
impl Provider for Echo {
    fn compress(
        &self,
        _codec: Codec,
        _level: i32,
        input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        output.write_all(input).map_err(|_| Error::Provider)
    }

    fn decompress(
        &self,
        _codec: Codec,
        input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        output.write_all(input).map_err(|_| Error::Provider)
    }
}

struct Never;
impl Provider for Never {
    fn compress(
        &self,
        _: Codec,
        _: i32,
        _: &[u8],
        _: &mut BoundedOutput,
    ) -> Result<(), Error> {
        panic!("unexpected codec invocation")
    }

    fn decompress(
        &self,
        _: Codec,
        _: &[u8],
        _: &mut BoundedOutput,
    ) -> Result<(), Error> {
        panic!("unexpected codec invocation")
    }
}

#[test]
fn pass_through_and_exact_budgets() {
    assert_eq!(
        encode(b"abc", Codec::None, None, limits(3, 4), &Never).unwrap(),
        b"\x00abc"
    );
    assert_eq!(decode(b"\x00abc", limits(4, 3), &Never).unwrap(), b"abc");
    assert_eq!(
        encode(b"", Codec::None, None, limits(0, 1), &Never).unwrap(),
        b"\x00"
    );
    assert_eq!(decode(b"\x00", limits(1, 0), &Never).unwrap(), b"");
    assert_eq!(
        encode(b"abc", Codec::None, None, limits(3, 3), &Never),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        decode(b"\x00abc", limits(4, 2), &Never),
        Err(Error::OutputLimit)
    );
}

#[test]
fn codec_ids_and_levels() {
    for (codec, id, default) in [
        (Codec::Gzip, 1, 6),
        (Codec::Brotli, 2, 11),
        (Codec::Zstd, 3, 3),
    ] {
        assert_eq!(Codec::from_header(id), Ok(codec));
        assert_eq!(codec.level(None), Ok(Some(default)));
        let packet = encode(b"x", codec, None, limits(1, 2), &Echo).unwrap();
        assert_eq!(packet, vec![id, b'x']);
        assert_eq!(decode(&packet, limits(2, 1), &Echo).unwrap(), b"x");
    }
    assert_eq!(Codec::None.level(Some(0)), Err(Error::Configuration));
    assert_eq!(Codec::Gzip.level(Some(10)), Err(Error::Configuration));
    assert_eq!(Codec::Brotli.level(Some(12)), Err(Error::Configuration));
    assert_eq!(Codec::Zstd.level(Some(0)), Err(Error::Configuration));
    assert_eq!(Codec::Zstd.level(Some(22)), Ok(Some(22)));
}

#[test]
fn invalid_headers_and_limits_precede_provider_invocation() {
    assert_eq!(decode(b"", limits(4, 4), &Never), Err(Error::MissingHeader));
    assert_eq!(
        decode(b"\xff", limits(4, 4), &Never),
        Err(Error::UnsupportedCodec)
    );
    assert_eq!(
        encode(b"abc", Codec::Gzip, None, limits(2, 2), &Never),
        Err(Error::InputLimit)
    );
    assert_eq!(
        encode(b"", Codec::Gzip, None, limits(1, 1), &Never),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        encode(b"", Codec::Gzip, Some(-1), limits(4, 4), &Never),
        Err(Error::Configuration)
    );
}

#[test]
fn provider_output_cannot_exceed_budget_even_if_error_is_ignored() {
    struct Overflow;
    impl Provider for Overflow {
        fn compress(
            &self,
            _: Codec,
            _: i32,
            _: &[u8],
            out: &mut BoundedOutput,
        ) -> Result<(), Error> {
            out.write_all(b"ab").unwrap();
            assert!(out.write_all(b"c").is_err());
            assert!(out.write_all(b"").is_err());
            Ok(())
        }

        fn decompress(
            &self,
            _: Codec,
            _: &[u8],
            out: &mut BoundedOutput,
        ) -> Result<(), Error> {
            out.write_all(b"abc").unwrap();
            assert!(out.write_all(b"d").is_err());
            Ok(())
        }
    }
    assert_eq!(
        encode(b"x", Codec::Gzip, None, limits(4, 3), &Overflow),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        decode(b"\x01x", limits(4, 3), &Overflow),
        Err(Error::OutputLimit)
    );
}

#[test]
fn output_budget_includes_prior_plugin_output() {
    assert_eq!(
        encode(b"abc", Codec::None, None, limits(1, 4), &Never).unwrap(),
        b"\x00abc"
    );
    assert_eq!(
        decode(b"\x01abc", limits(4, 2), &Echo),
        Err(Error::OutputLimit)
    );
}
