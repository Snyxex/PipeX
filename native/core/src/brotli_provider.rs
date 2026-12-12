//! Internal binary Brotli codec for the compression wire layer.
use crate::compression_wire::{BoundedOutput, Codec, Error, Provider};
use brotli::enc::{BrotliEncoderParams, StandardAlloc};
use brotli::{BrotliCompress, BrotliDecompressStream, BrotliResult, BrotliState};
use std::io::Write;

pub struct BrotliProvider;

const CHUNK: usize = 8192;

impl Provider for BrotliProvider {
    fn compress(
        &self,
        codec: Codec,
        level: i32,
        mut input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        if codec != Codec::Brotli {
            return Err(Error::UnsupportedCodec);
        }
        if !(0..=11).contains(&level) {
            return Err(Error::Configuration);
        }
        let params = BrotliEncoderParams {
            quality: level,
            lgwin: 22,
            ..Default::default()
        };
        BrotliCompress(&mut input, output, &params).map_err(|_| Error::Provider)?;
        Ok(())
    }

    fn decompress(
        &self,
        codec: Codec,
        mut input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        if codec != Codec::Brotli {
            return Err(Error::UnsupportedCodec);
        }
        // Node uses the standard Brotli window range, without the large-window extension.
        let mut state = BrotliState::new_strict(
            StandardAlloc::default(),
            StandardAlloc::default(),
            StandardAlloc::default(),
        );
        let mut scratch = [0; CHUNK];
        let mut total = 0;
        loop {
            // Keep per-call input offsets within the decoder's 32-bit bit-reader range.
            let chunk = &input[..input.len().min(CHUNK)];
            let mut available = chunk.len();
            let mut consumed = 0;
            let mut space = scratch.len();
            let mut produced = 0;
            let status = BrotliDecompressStream(
                &mut available,
                &mut consumed,
                chunk,
                &mut space,
                &mut produced,
                &mut scratch,
                &mut total,
                &mut state,
            );
            output
                .write_all(&scratch[..produced])
                .map_err(|_| Error::Provider)?;
            input = &input[consumed..];
            match status {
                // The binary plugin ignores any suffix after the first complete stream.
                BrotliResult::ResultSuccess => return Ok(()),
                BrotliResult::NeedsMoreInput if consumed > 0 && !input.is_empty() => {}
                BrotliResult::NeedsMoreOutput if produced > 0 => {}
                _ => return Err(Error::Provider),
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
    // Existing independent binary record in compression-migration.json.
    const PACKET: &[u8] = &[
        2, 27, 27, 0, 248, 143, 148, 172, 237, 145, 18, 42, 237, 191, 1, 176, 202, 224, 196, 60,
        145, 192, 117, 50,
    ];

    #[test]
    fn first_complete_stream_ignores_suffix() {
        let expected = b"PipeX\x00\xff".repeat(4);
        for suffix in [&[][..], &[0], &[255], &PACKET[1..]] {
            assert_eq!(
                decode(&[PACKET, suffix].concat(), LIMITS, &BrotliProvider).unwrap(),
                expected
            );
        }
        assert!(decode(&[2, 59], LIMITS, &BrotliProvider)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn rejects_truncation_and_extended_window() {
        for end in 1..PACKET.len() {
            assert_eq!(
                decode(&PACKET[..end], LIMITS, &BrotliProvider),
                Err(Error::Provider)
            );
        }
        for packet in [&[2, 33, 0, 0, 4, 65, 3][..], &[2, 15, 0, 128, 65, 3]] {
            assert_eq!(decode(packet, LIMITS, &BrotliProvider).unwrap(), b"A");
        }
        assert_eq!(
            decode(&[2, 17, 25, 0, 0, 2, 65, 3], LIMITS, &BrotliProvider),
            Err(Error::Provider)
        );
    }

    #[test]
    fn levels_and_bounded_input_output_chunks() {
        let mut seed = 12345u32;
        let data: Vec<_> = (0..32769)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            })
            .collect();
        for level in std::iter::once(None).chain((0..=11).map(Some)) {
            let packet = encode(&data, Codec::Brotli, level, LIMITS, &BrotliProvider).unwrap();
            assert_eq!(packet[0], 2);
            assert!(packet.len() > CHUNK);
            assert_eq!(decode(&packet, LIMITS, &BrotliProvider).unwrap(), data);
        }
    }

    #[test]
    fn charges_whole_input_and_prefix_and_limits_expansion() {
        let exact = Limits {
            max_input: PACKET.len() as u64,
            max_output: 28,
        };
        assert_eq!(decode(PACKET, exact, &BrotliProvider).unwrap().len(), 28);
        assert_eq!(
            decode(
                PACKET,
                Limits {
                    max_output: 27,
                    ..exact
                },
                &BrotliProvider
            ),
            Err(Error::OutputLimit)
        );
        let padded = [PACKET, &[0; 8]].concat();
        assert_eq!(
            decode(
                &padded,
                Limits {
                    max_input: 31,
                    max_output: 28
                },
                &BrotliProvider
            ),
            Err(Error::InputLimit)
        );
        let data = b"binary\0fixture";
        let packet = encode(data, Codec::Brotli, None, LIMITS, &BrotliProvider).unwrap();
        let limit = Limits {
            max_output: packet.len() as u64,
            ..LIMITS
        };
        assert_eq!(
            encode(data, Codec::Brotli, None, limit, &BrotliProvider)
                .unwrap()
                .len(),
            packet.len()
        );
        assert_eq!(
            encode(
                data,
                Codec::Brotli,
                None,
                Limits {
                    max_output: limit.max_output - 1,
                    ..limit
                },
                &BrotliProvider
            ),
            Err(Error::OutputLimit)
        );
    }
}
