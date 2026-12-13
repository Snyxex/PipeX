//! Internal binary Zstandard provider.
use crate::compression_wire::{BoundedOutput, Codec, Error, Provider};
use std::io::{self, Write};
use zstd::stream::{
    raw::{Decoder, Operation},
    write::Encoder,
};
use zstd::zstd_safe::{DParameter, MAGICNUMBER, MAGIC_SKIPPABLE_MASK, MAGIC_SKIPPABLE_START};

const WINDOW_LOG: u32 = 23;

#[derive(Default)]
pub struct ZstdProvider<'a> {
    dictionary: &'a [u8],
}

impl<'a> ZstdProvider<'a> {
    pub fn with_dictionary(dictionary: &'a [u8]) -> Result<Self, Error> {
        if !(1..=1024 * 1024).contains(&dictionary.len()) {
            return Err(Error::Configuration);
        }
        Ok(Self { dictionary })
    }
}

// Only called on the exact remainder after a complete frame.
fn starts_next_frame(remainder: &[u8]) -> bool {
    remainder.first_chunk::<4>().is_some_and(|bytes| {
        let magic = u32::from_le_bytes(*bytes);
        magic == MAGICNUMBER || magic & MAGIC_SKIPPABLE_MASK == MAGIC_SKIPPABLE_START
    })
}

impl Provider for ZstdProvider<'_> {
    fn compress(
        &self,
        codec: Codec,
        level: i32,
        input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        if codec != Codec::Zstd {
            return Err(Error::UnsupportedCodec);
        }
        if !(1..=22).contains(&level) {
            return Err(Error::Configuration);
        }
        let write_frame = || -> io::Result<()> {
            let mut encoder = Encoder::with_dictionary(output, level, self.dictionary)?;
            encoder.include_checksum(true)?;
            encoder.window_log(WINDOW_LOG)?;
            encoder.set_pledged_src_size(Some(input.len() as u64))?;
            encoder.write_all(input)?;
            encoder.finish()?;
            Ok(())
        };
        write_frame().map_err(|_| Error::Provider)
    }

    fn decompress(
        &self,
        codec: Codec,
        mut input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        if codec != Codec::Zstd {
            return Err(Error::UnsupportedCodec);
        }
        let mut decoder = Decoder::with_dictionary(self.dictionary).map_err(|_| Error::Provider)?;
        decoder
            .set_parameter(DParameter::WindowLogMax(WINDOW_LOG))
            .map_err(|_| Error::Provider)?;
        let mut scratch = [0; 8192];
        loop {
            let status = decoder
                .run_on_buffers(input, &mut scratch)
                .map_err(|_| Error::Provider)?;
            if status.bytes_read == 0 && status.bytes_written == 0 && status.remaining != 0 {
                return Err(Error::Provider);
            }
            input = &input[status.bytes_read..];
            output
                .write_all(&scratch[..status.bytes_written])
                .map_err(|_| Error::Provider)?;
            if status.remaining == 0 {
                if !starts_next_frame(input) {
                    return Ok(());
                }
                // SessionOnly retains the dictionary and window-log limit.
                decoder.reinit().map_err(|_| Error::Provider)?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compression_wire::{decode, encode};
    use crate::pipeline::Limits;

    const LIMITS: Limits = Limits {
        max_input: 131072,
        max_output: 131072,
    };
    const FRAME: &[u8] = &[40, 181, 47, 253, 36, 1, 9, 0, 0, 97, 91, 110, 140, 169];
    const SKIP: &[u8] = &[95, 42, 77, 24, 2, 0, 0, 0, 40, 181];

    fn read(parts: &[&[u8]]) -> Result<Vec<u8>, Error> {
        let mut packet = vec![3];
        for part in parts {
            packet.extend_from_slice(part);
        }
        decode(&packet, LIMITS, &ZstdProvider::default())
    }

    #[test]
    fn classifies_suffix_only_after_validated_frame() {
        for prefix in [FRAME, SKIP] {
            for n in 0..4 {
                assert_eq!(read(&[FRAME, &prefix[..n]]).unwrap(), b"a");
            }
            assert_eq!(read(&[FRAME, &prefix[..4]]), Err(Error::Provider));
        }
        assert_eq!(read(&[SKIP, FRAME, SKIP, FRAME, SKIP]).unwrap(), b"aa");
        assert_eq!(read(&[FRAME, &[0], FRAME]).unwrap(), b"a");
        assert_eq!(read(&[&[0], FRAME]), Err(Error::Provider));
        assert_eq!(read(&[]), Err(Error::Provider));
        let mut bad = FRAME.to_vec();
        *bad.last_mut().unwrap() ^= 1;
        assert_eq!(read(&[FRAME, &bad, FRAME]), Err(Error::Provider));
        assert_eq!(read(&[FRAME, &SKIP[..9]]), Err(Error::Provider));
    }

    #[test]
    fn enforces_window_and_cumulative_budget() {
        assert!(read(&[&[40, 181, 47, 253, 0, 104, 1, 0, 0]])
            .unwrap()
            .is_empty());
        assert_eq!(
            read(&[&[40, 181, 47, 253, 0, 112, 1, 0, 0]]),
            Err(Error::Provider)
        );
        let packet = [&[3][..], FRAME, FRAME].concat();
        let exact = Limits {
            max_input: packet.len() as u64,
            max_output: 2,
        };
        let provider = ZstdProvider::default();
        assert_eq!(decode(&packet, exact, &provider).unwrap(), b"aa");
        assert_eq!(
            decode(
                &packet,
                Limits {
                    max_output: 1,
                    ..exact
                },
                &provider
            ),
            Err(Error::OutputLimit)
        );
        assert_eq!(
            decode(
                &packet,
                Limits {
                    max_input: exact.max_input - 1,
                    ..exact
                },
                &provider
            ),
            Err(Error::InputLimit)
        );
    }

    fn synthetic_dictionary() -> Vec<u8> {
        let mut seed = 31u32;
        (0..8192)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn reuses_dictionary_across_exact_buffer_boundaries() {
        let dict = synthetic_dictionary();
        let provider = ZstdProvider::with_dictionary(&dict).unwrap();
        let frame = encode(&dict, Codec::Zstd, None, LIMITS, &provider).unwrap();
        assert_eq!(
            decode(&frame, LIMITS, &ZstdProvider::default()),
            Err(Error::Provider)
        );
        let mut packet = [&frame[..], &frame[1..], &frame[1..]].concat();
        let expected = dict.repeat(3);
        let exact = Limits {
            max_output: expected.len() as u64,
            ..LIMITS
        };
        assert_eq!(decode(&packet, exact, &provider).unwrap(), expected);
        assert_eq!(
            decode(
                &packet,
                Limits {
                    max_output: exact.max_output - 1,
                    ..exact
                },
                &provider
            ),
            Err(Error::OutputLimit)
        );
        *packet.last_mut().unwrap() ^= 1;
        assert_eq!(decode(&packet, exact, &provider), Err(Error::Provider));
    }

    #[test]
    fn dictionary_size_and_required_contents() {
        for n in [0, 1, 1048576, 1048577] {
            assert_eq!(
                ZstdProvider::with_dictionary(&vec![65; n]).is_ok(),
                (1..=1048576).contains(&n)
            );
        }
        let dict = synthetic_dictionary();
        let data = &dict[3072..5120];
        let provider = ZstdProvider::with_dictionary(&dict).unwrap();
        let packet = encode(data, Codec::Zstd, None, LIMITS, &provider).unwrap();
        assert_eq!(decode(&packet, LIMITS, &provider).unwrap(), data);
        assert_eq!(
            decode(&packet, LIMITS, &ZstdProvider::default()),
            Err(Error::Provider)
        );
        assert_eq!(
            decode(
                &packet,
                LIMITS,
                &ZstdProvider::with_dictionary(&[65; 8192]).unwrap()
            ),
            Err(Error::Provider)
        );
    }

    #[test]
    fn all_levels_include_checksum_and_prefix_in_budget() {
        let provider = ZstdProvider::default();
        for level in std::iter::once(None).chain((1..=22).map(Some)) {
            let data = b"PipeX\0\xff";
            let packet = encode(data, Codec::Zstd, level, LIMITS, &provider).unwrap();
            assert_eq!(packet[0], 3);
            assert_ne!(packet[5] & 4, 0);
            assert_eq!(decode(&packet, LIMITS, &provider).unwrap(), data);
            let exact = Limits {
                max_output: packet.len() as u64,
                ..LIMITS
            };
            assert_eq!(
                encode(data, Codec::Zstd, level, exact, &provider)
                    .unwrap()
                    .len(),
                packet.len()
            );
            assert_eq!(
                encode(
                    data,
                    Codec::Zstd,
                    level,
                    Limits {
                        max_output: exact.max_output - 1,
                        ..exact
                    },
                    &provider
                ),
                Err(Error::OutputLimit)
            );
        }
    }
}
