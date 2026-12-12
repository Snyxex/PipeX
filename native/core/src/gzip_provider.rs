//! Internal binary Gzip provider.
use crate::compression_wire::{BoundedOutput, Codec, Error, Provider};
use flate2::{write::GzEncoder, Compression, Decompress, FlushDecompress, Status};
use std::io::Write;

pub struct GzipProvider;

impl Provider for GzipProvider {
    fn compress(
        &self,
        codec: Codec,
        level: i32,
        input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        if codec != Codec::Gzip {
            return Err(Error::UnsupportedCodec);
        }
        if !(0..=9).contains(&level) {
            return Err(Error::Configuration);
        }
        let mut encoder = GzEncoder::new(output, Compression::new(level as u32));
        encoder.write_all(input).map_err(|_| Error::Provider)?;
        encoder.finish().map_err(|_| Error::Provider)?;
        Ok(())
    }

    fn decompress(
        &self,
        codec: Codec,
        input: &[u8],
        output: &mut BoundedOutput,
    ) -> Result<(), Error> {
        if codec != Codec::Gzip {
            return Err(Error::UnsupportedCodec);
        }
        if input.is_empty() {
            return Err(Error::Provider);
        }
        let mut remaining = input;
        let mut scratch = [0u8; 8192];
        loop {
            let mut member = Decompress::new_gzip(15);
            loop {
                let before_in = member.total_in();
                let before_out = member.total_out();
                let status = member
                    .decompress(remaining, &mut scratch, FlushDecompress::None)
                    .map_err(|_| Error::Provider)?;
                let consumed = (member.total_in() - before_in) as usize;
                let produced = (member.total_out() - before_out) as usize;
                remaining = &remaining[consumed..];
                output
                    .write_all(&scratch[..produced])
                    .map_err(|_| Error::Provider)?;
                if status == Status::StreamEnd {
                    break;
                }
                if consumed == 0 && produced == 0 {
                    return Err(Error::Provider);
                }
            }
            // StreamEnd includes validation of this member's trailer.
            if remaining.is_empty() || remaining[0] == 0 {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compression_wire::{decode, encode};
    use crate::pipeline::Limits;

    fn limits() -> Limits {
        Limits {
            max_input: 4096,
            max_output: 4096,
        }
    }

    fn unhex(value: &str) -> Vec<u8> {
        (0..value.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&value[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn legacy_decoder_vectors() {
        let empty = unhex("011f8b08000000000002ff03000000000000000000");
        let binary = unhex("011f8b08000000000002ff0bc82c488d60f81f808d020082f904311c000000");
        assert_eq!(decode(&empty, limits(), &GzipProvider).unwrap(), b"");
        assert_eq!(
            decode(&binary, limits(), &GzipProvider).unwrap(),
            b"PipeX\x00\xff".repeat(4)
        );
    }

    #[test]
    fn all_levels_and_concatenated_members() {
        let input = b"PipeX\x00\xff".repeat(40);
        for level in 0..=9 {
            let packet = encode(&input, Codec::Gzip, Some(level), limits(), &GzipProvider).unwrap();
            assert_eq!(packet[0], 1);
            assert_eq!(decode(&packet, limits(), &GzipProvider).unwrap(), input);
        }
        let mut packet = encode(b"a", Codec::Gzip, None, limits(), &GzipProvider).unwrap();
        let other = encode(b"b", Codec::Gzip, None, limits(), &GzipProvider).unwrap();
        packet.extend_from_slice(&other[1..]);
        assert_eq!(decode(&packet, limits(), &GzipProvider).unwrap(), b"ab");
    }

    #[test]
    fn corruption_and_truncation() {
        let packet = encode(b"PipeX", Codec::Gzip, None, limits(), &GzipProvider).unwrap();
        for end in 1..packet.len() {
            assert!(decode(&packet[..end], limits(), &GzipProvider).is_err());
        }
        let mut corrupt = packet;
        let crc = corrupt.len() - 8;
        corrupt[crc] ^= 1;
        assert!(decode(&corrupt, limits(), &GzipProvider).is_err());
    }

    #[test]
    fn output_budget_includes_prefix_and_bounds_expansion() {
        let input = vec![0; 1024];
        let packet = encode(&input, Codec::Gzip, None, limits(), &GzipProvider).unwrap();
        let small = Limits {
            max_output: 32,
            ..limits()
        };
        assert_eq!(
            decode(&packet, small, &GzipProvider),
            Err(Error::OutputLimit)
        );
        let short = Limits {
            max_output: packet.len() as u64 - 1,
            ..limits()
        };
        assert_eq!(
            encode(&input, Codec::Gzip, None, short, &GzipProvider),
            Err(Error::OutputLimit)
        );
    }

    #[test]
    fn validates_long_optional_headers_and_header_checksum() {
        let mut packet = unhex("011f8b081a000000000003");
        for _ in 0..2 {
            packet.extend(std::iter::repeat_n(b'A', 65536));
            packet.push(0);
        }
        let checksum = packet.len();
        packet.extend(unhex("19c94b040043beb7e801000000"));
        let limits = Limits {
            max_input: packet.len() as u64,
            max_output: 1,
        };
        assert_eq!(decode(&packet, limits, &GzipProvider).unwrap(), b"a");
        packet[checksum] ^= 1;
        assert_eq!(decode(&packet, limits, &GzipProvider), Err(Error::Provider));
        assert_eq!(
            decode(&packet[..checksum - 1], limits, &GzipProvider),
            Err(Error::Provider)
        );
    }

    #[test]
    fn validates_each_trailer_before_applying_suffix_rule() {
        let packet = unhex("011f8b08000000000000034b040043beb7e801000000");
        let member = &packet[1..];
        for suffix in [vec![0, 1], [vec![0], member.to_vec()].concat()] {
            assert_eq!(
                decode(&[packet.clone(), suffix].concat(), limits(), &GzipProvider).unwrap(),
                b"a"
            );
        }
        for suffix in [member[..member.len() - 1].to_vec(), vec![1]] {
            assert_eq!(
                decode(&[packet.clone(), suffix].concat(), limits(), &GzipProvider),
                Err(Error::Provider)
            );
        }
        for offset in [4, 8] {
            let mut corrupt = member.to_vec();
            corrupt[member.len() - offset] ^= 1;
            assert_eq!(
                decode(
                    &[packet.clone(), corrupt, vec![0]].concat(),
                    limits(),
                    &GzipProvider
                ),
                Err(Error::Provider)
            );
        }
        assert_eq!(
            decode(
                &[vec![1, 0], member.to_vec()].concat(),
                limits(),
                &GzipProvider
            ),
            Err(Error::Provider)
        );
    }

    #[test]
    fn shares_limits_across_members_and_output_chunks() {
        let input = vec![65; 17000];
        let wide = Limits {
            max_input: 40000,
            max_output: 40000,
        };
        let mut packet = encode(&input, Codec::Gzip, None, wide, &GzipProvider).unwrap();
        packet.extend_from_within(1..);
        let exact = Limits {
            max_output: 34000,
            ..wide
        };
        assert_eq!(
            decode(&packet, exact, &GzipProvider).unwrap(),
            input.repeat(2)
        );
        assert_eq!(
            decode(
                &packet,
                Limits {
                    max_output: 33999,
                    ..wide
                },
                &GzipProvider
            ),
            Err(Error::OutputLimit)
        );
    }

    #[test]
    fn unsupported_codec_fails_closed() {
        assert_eq!(
            encode(b"a", Codec::Brotli, None, limits(), &GzipProvider),
            Err(Error::UnsupportedCodec)
        );
        assert_eq!(
            decode(&[3, 0], limits(), &GzipProvider),
            Err(Error::UnsupportedCodec)
        );
    }
}
