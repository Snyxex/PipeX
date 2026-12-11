//! Restricted reader for the three-field PipeX serialization manifest.
//! Not a general MessagePack decoder; unsupported representations must remain
//! on the reference TypeScript path until compatibility is established.
use crate::frame_limits::{Error as FrameError, Scanner};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Frame(FrameError),
    Shape,
    Unsupported,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Manifest<'a> {
    pub plugins: Vec<&'a str>,
    pub timestamp_ms: u64,
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        if n > self.rest.len() {
            return Err(Error::Shape);
        }
        let (head, tail) = self.rest.split_at(n);
        self.rest = tail;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    fn unsigned(&mut self, n: usize) -> Result<u64, Error> {
        Ok(self.take(n)?.iter().fold(0, |v, b| (v << 8) | u64::from(*b)))
    }

    fn length(&mut self, n: usize) -> Result<usize, Error> {
        usize::try_from(self.unsigned(n)?).map_err(|_| Error::Shape)
    }

    fn map_len(&mut self) -> Result<usize, Error> {
        match self.byte()? {
            b @ 0x80..=0x8f => Ok(usize::from(b & 15)),
            0xde => self.length(2),
            0xdf => self.length(4),
            _ => Err(Error::Unsupported),
        }
    }

    fn array_len(&mut self) -> Result<usize, Error> {
        match self.byte()? {
            b @ 0x90..=0x9f => Ok(usize::from(b & 15)),
            0xdc => self.length(2),
            0xdd => self.length(4),
            _ => Err(Error::Shape),
        }
    }

    fn string(&mut self) -> Result<&'a str, Error> {
        let n = match self.byte()? {
            b @ 0xa0..=0xbf => usize::from(b & 31),
            0xd9 => self.length(1)?,
            0xda => self.length(2)?,
            0xdb => self.length(4)?,
            _ => return Err(Error::Unsupported),
        };
        std::str::from_utf8(self.take(n)?).map_err(|_| Error::Unsupported)
    }

    fn number(&mut self) -> Result<u64, Error> {
        let v = match self.byte()? {
            b @ 0..=0x7f => f64::from(b),
            0xcc => self.unsigned(1)? as f64,
            0xcd => self.unsigned(2)? as f64,
            0xce => self.unsigned(4)? as f64,
            0xd0 => self.byte()? as i8 as f64,
            0xd1 => self.unsigned(2)? as i16 as f64,
            0xd2 => self.unsigned(4)? as i32 as f64,
            0xca => f64::from(f32::from_bits(self.unsigned(4)? as u32)),
            0xcb => f64::from_bits(self.unsigned(8)?),
            // 64-bit integer tags may decode as BigInt in the JS reference.
            0xcf | 0xd3 => return Err(Error::Unsupported),
            _ => return Err(Error::Shape),
        };
        if !v.is_finite() || !(0.0..=9_007_199_254_740_991.0).contains(&v) || v.fract() != 0.0 {
            return Err(Error::Shape);
        }
        Ok(v as u64)
    }
}

/// Read exactly one bounded frame. Strings borrow from the input; the plugin
/// list is limited to 256 entries before allocating. No authenticity implied.
pub fn decode(input: &[u8], max_frame_bytes: u64) -> Result<Manifest<'_>, Error> {
    let mut scanner = Scanner::new(max_frame_bytes, 1);
    scanner.scan(input).map_err(Error::Frame)?;
    if scanner.finish().map_err(Error::Frame)? != 1 {
        return Err(Error::Shape);
    }
    let mut reader = Reader { rest: input };
    if reader.map_len()? != 3 {
        return Err(Error::Unsupported);
    }
    let mut version = None;
    let mut plugins = None;
    let mut timestamp = None;
    for _ in 0..3 {
        match reader.string()? {
            "__pipex_v" if version.is_none() => version = Some(reader.number()?),
            "plugins" if plugins.is_none() => {
                let n = reader.array_len()?;
                if n > 256 {
                    return Err(Error::Shape);
                }
                let mut values = Vec::with_capacity(n);
                for _ in 0..n {
                    let value = reader.string()?;
                    if value.encode_utf16().take(257).count() > 256 {
                        return Err(Error::Shape);
                    }
                    values.push(value);
                }
                plugins = Some(values);
            }
            "ts" if timestamp.is_none() => timestamp = Some(reader.number()?),
            _ => return Err(Error::Unsupported),
        }
    }
    if version != Some(1) || !reader.rest.is_empty() {
        return Err(Error::Shape);
    }
    Ok(Manifest {
        plugins: plugins.ok_or(Error::Shape)?,
        timestamp_ms: timestamp.ok_or(Error::Shape)?,
    })
}
