//! M08b candidate. Register only with a reviewed, Cargo-resolved dependency.
use crate::compression_wire::{BoundedOutput, Codec, Error, Provider};
use flate2::{bufread::MultiGzDecoder, write::GzEncoder, Compression};
use std::io::{self, Write};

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
        // Decode concatenated members, checking each member's trailer.
        // Trailing padding behavior must be compared with Node before routing.
        let mut decoder = MultiGzDecoder::new(input);
        io::copy(&mut decoder, output).map_err(|_| Error::Provider)?;
        if !decoder.into_inner().is_empty() {
            return Err(Error::Provider);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compression_wire::{decode, encode};
    use crate::pipeline::Limits;

    fn limits() -> Limits {
        Limits { max_input: 4096, max_output: 4096 }
    }

    fn unhex(value: &str) -> Vec<u8> {
        (0..value.len()).step_by(2)
            .map(|i| u8::from_str_radix(&value[i..i+2], 16).unwrap())
            .collect()
    }

    #[test]
    fn legacy_decoder_vectors() {
        let empty = unhex("011f8b08000000000002ff03000000000000000000");
        let binary = unhex("011f8b08000000000002ff0bc82c488d60f81f808d020082f904311c000000");
        assert_eq!(decode(&empty, limits(), &GzipProvider).unwrap(), b"");
        assert_eq!(decode(&binary, limits(), &GzipProvider).unwrap(), b"PipeX\x00\xff".repeat(4));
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
        let small = Limits { max_output: 32, ..limits() };
        assert_eq!(decode(&packet, small, &GzipProvider), Err(Error::OutputLimit));
        let short = Limits { max_output: packet.len() as u64 - 1, ..limits() };
        assert_eq!(encode(&input, Codec::Gzip, None, short, &GzipProvider), Err(Error::OutputLimit));
    }

    #[test]
    fn unsupported_codec_fails_closed() {
        assert_eq!(encode(b"a", Codec::Brotli, None, limits(), &GzipProvider), Err(Error::UnsupportedCodec));
        assert_eq!(decode(&[3, 0], limits(), &GzipProvider), Err(Error::UnsupportedCodec));
    }
}
