//! The Sun/NeXT `.snd` container (07 §2.1 "AU µ-law"; 09 line 599), which the pure-Rust decoder lacks: a 24-byte
//! big-endian header (magic, data offset, data size, encoding, rate, channels) and interleaved big-endian samples.
//! µ-law and A-law follow ITU-T G.711; the linear encodings convert by `s / 2^(bits-1)`.

use super::{DecodeError, Feeder, Sink, Summary, checked};
use crate::format::Format;

/// Frames fed to the sink at a time.
const CHUNK: usize = 4_096;

/// The sample encodings read, with their bytes per sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    MuLaw,
    ALaw,
    Linear8,
    Linear16,
    Linear24,
    Linear32,
    Float32,
    Float64,
}

impl Encoding {
    fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Self::MuLaw,
            2 => Self::Linear8,
            3 => Self::Linear16,
            4 => Self::Linear24,
            5 => Self::Linear32,
            6 => Self::Float32,
            7 => Self::Float64,
            27 => Self::ALaw,
            _ => return None,
        })
    }

    fn bytes(self) -> usize {
        match self {
            Self::MuLaw | Self::ALaw | Self::Linear8 => 1,
            Self::Linear16 => 2,
            Self::Linear24 => 3,
            Self::Linear32 | Self::Float32 => 4,
            Self::Float64 => 8,
        }
    }

    fn bit_depth(self) -> u32 {
        match self {
            Self::MuLaw | Self::ALaw | Self::Linear8 => 8,
            Self::Linear16 => 16,
            Self::Linear24 => 24,
            Self::Linear32 | Self::Float32 => 32,
            Self::Float64 => 64,
        }
    }

    /// One sample from its bytes (exactly [`Encoding::bytes`] of them).
    fn sample(self, b: &[u8]) -> f32 {
        let int = |s: i32, bits: u32| (f64::from(s) / f64::from(1_u32 << (bits - 1))) as f32;
        match (self, b) {
            (Self::MuLaw, [x]) => int(mu_law(*x), 16),
            (Self::ALaw, [x]) => int(a_law(*x), 16),
            (Self::Linear8, [x]) => int(i32::from(i8::from_be_bytes([*x])), 8),
            (Self::Linear16, [a, c]) => int(i32::from(i16::from_be_bytes([*a, *c])), 16),
            (Self::Linear24, [a, c, d]) => int(i32::from_be_bytes([*a, *c, *d, 0]) >> 8, 24),
            (Self::Linear32, [a, c, d, e]) => int(i32::from_be_bytes([*a, *c, *d, *e]), 32),
            (Self::Float32, [a, c, d, e]) => f32::from_be_bytes([*a, *c, *d, *e]),
            (Self::Float64, [a, c, d, e, f, g, h, i]) => f64::from_be_bytes([*a, *c, *d, *e, *f, *g, *h, *i]) as f32,
            _ => 0.0,
        }
    }
}

/// G.711 µ-law to a 16-bit linear value.
pub(crate) fn mu_law(byte: u8) -> i32 {
    let u = !byte;
    let exponent = u32::from((u >> 4) & 0x07);
    let mantissa = i32::from(u & 0x0F);
    let magnitude = (((mantissa << 3) + 0x84) << exponent) - 0x84;
    if u & 0x80 != 0 { -magnitude } else { magnitude }
}

/// G.711 A-law to a 16-bit linear value.
pub(crate) fn a_law(byte: u8) -> i32 {
    let a = byte ^ 0x55;
    let exponent = u32::from((a >> 4) & 0x07);
    let mantissa = i32::from(a & 0x0F);
    let magnitude = if exponent == 0 { (mantissa << 4) + 8 } else { ((mantissa << 4) + 0x108) << (exponent - 1) };
    if a & 0x80 != 0 { magnitude } else { -magnitude }
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The header's numbers.
struct Header {
    offset: usize,
    end: usize,
    encoding: Encoding,
    rate: u32,
    channels: u32,
}

/// The header of a file of `total` bytes whose first bytes are `bytes` (the whole file when decoding; the head when
/// probing, C81A-R1H-01): the data runs from the header's offset for its declared size, unless that size is the
/// unknown marker or passes the file's end, where the file ends it.
fn header(bytes: &[u8], total: u64) -> Result<Header, DecodeError> {
    let total = usize::try_from(total).unwrap_or(usize::MAX);
    let short = || DecodeError::Failed("the AU header is incomplete".to_owned());
    let offset = be32(bytes, 4).ok_or_else(short)?;
    let size = be32(bytes, 8).ok_or_else(short)?;
    let code = be32(bytes, 12).ok_or_else(short)?;
    let rate = be32(bytes, 16).ok_or_else(short)?;
    let channels = be32(bytes, 20).ok_or_else(short)?;
    let offset = usize::try_from(offset).unwrap_or(usize::MAX);
    if offset < 24 || offset > total {
        return Err(DecodeError::Failed("the AU data offset is outside the file".to_owned()));
    }
    let encoding = Encoding::of(code)
        .ok_or_else(|| DecodeError::Unsupported(format!("AU encoding {code} is not one Toontown reads")))?;
    // A declared size past the file is not believed (the file ends the data); 0xFFFFFFFF means "unknown".
    let end = match usize::try_from(size) {
        Ok(n) if size != u32::MAX => offset.saturating_add(n).min(total),
        _ => total,
    };
    Ok(Header { offset, end, encoding, rate, channels })
}

/// The header alone (the probe): `head` holds at least the header of a file of `file_size` bytes.
///
/// # Errors
/// As [`decode`].
pub fn probe(head: &[u8], file_size: u64) -> Result<(super::Stream, u64), DecodeError> {
    let h = header(head, file_size)?;
    let stream = checked(Format::Au, h.channels, h.rate, Some(h.encoding.bit_depth()))?;
    let frame = h.encoding.bytes() * h.channels as usize;
    Ok((stream, ((h.end - h.offset) / frame) as u64))
}

/// Decodes an AU file.
///
/// # Errors
/// `sound.importFailed` for a damaged header, `sound.formatUnsupported` for an encoding or bound outside the engine's.
pub fn decode(bytes: &[u8], sink: &mut dyn Sink) -> Result<Summary, DecodeError> {
    let h = header(bytes, bytes.len() as u64)?;
    let stream = checked(Format::Au, h.channels, h.rate, Some(h.encoding.bit_depth()))?;
    let width = h.encoding.bytes();
    let frame = width * h.channels as usize;
    let data = bytes.get(h.offset..h.end).unwrap_or_default();
    let whole = data.len() / frame;
    if whole == 0 {
        return Err(DecodeError::Failed("the AU file holds no sound".to_owned()));
    }
    let mut feeder = Feeder::new(stream, sink)?;
    let mut at = 0;
    while at < whole {
        let n = CHUNK.min(whole - at);
        let base = at * frame;
        feeder.block(n, |c, f| {
            let o = base + f * frame + c * width;
            data.get(o..o + width).map_or(0.0, |b| h.encoding.sample(b))
        })?;
        at += n;
    }
    Ok(Summary { stream: feeder.stream, frames: feeder.frames, repaired: feeder.repaired, bad_packets: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g711_matches_its_reference_points() {
        // ITU-T G.711 tables: the codes for zero and full scale.
        assert_eq!(mu_law(0xFF), 0);
        assert_eq!(mu_law(0x7F), 0);
        assert_eq!(mu_law(0x80), 32_124);
        assert_eq!(mu_law(0x00), -32_124);
        assert_eq!(a_law(0xD5), 8);
        assert_eq!(a_law(0x55), -8);
        assert_eq!(a_law(0xAA), 32_256);
        assert_eq!(a_law(0x2A), -32_256);
    }

    #[test]
    fn an_offset_past_the_end_is_damaged_not_a_crash() {
        let mut b = b".snd".to_vec();
        for v in [1_000_u32, 8, 1, 8_000, 1] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        let mut pcm = super::super::Pcm::default();
        assert_eq!(decode(&b, &mut pcm).unwrap_err().code(), "sound.importFailed");
    }
}
