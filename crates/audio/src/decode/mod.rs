//! Decoding a sound file to f32 PCM at its own rate, mono or stereo (07 §2.1; design note 1 §3).
//!
//! One front over the pure-Rust decoder (`symphonia`, no SIMD so every system decodes the same samples, H-2) and our
//! own reader of the Sun/NeXT container ([`au`]). Every size is taken from data actually read, never from a header's
//! claim: frames are counted as they are decoded, and a declared length past the bytes present is simply not reached.
//! Integer samples convert by `s / 2^(bits-1)` exactly; channels past two are down-mixed to stereo once, here.

pub mod au;

use std::sync::Arc;

use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::format::Format;

/// Lowest sample rate read (07 line 115 asks 8 kHz).
pub const MIN_RATE: u32 = 8_000;
/// Highest sample rate read (07 asks up to 96 kHz; SI-282 bounds at 192 kHz).
pub const MAX_RATE: u32 = 192_000;
/// Most channels a file may carry (down-mixed to stereo; SI-282).
pub const MAX_CHANNELS: u32 = 32;
/// Largest file read (SI-282).
pub const MAX_FILE_BYTES: u64 = 8 << 30;
/// Largest decoded PCM kept, in bytes of f32 samples after the down-mix (design note 1 §3 item 5).
pub const MAX_DECODED_BYTES: u64 = 4 << 30;
/// D1's warning: a sound longer than this many seconds…
pub const WARN_SECONDS: f64 = 3_600.0;
/// …or larger than this many decoded bytes.
pub const WARN_DECODED_BYTES: u64 = 2_000_000_000;
/// Packets that fail to decode before the file is refused: 1 % of the packets or this many, whichever is fewer.
pub const MAX_BAD_PACKETS: u64 = 1_000;

/// Why a file cannot be read; each maps to one of 07 §2.4's codes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    /// `sound.formatUnsupported`: not a sound format, or one the engine does not read, or out of its bounds.
    #[error("{0}")]
    Unsupported(String),
    /// `sound.importFailed`: a format the engine reads, but the bytes are damaged.
    #[error("{0}")]
    Failed(String),
    /// `sound.tooLarge` past the hard bound (an error even with `allowLarge`).
    #[error("{0}")]
    TooLarge(String),
}

impl DecodeError {
    /// The message code (07 §2.4).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported(_) => "sound.formatUnsupported",
            Self::Failed(_) => "sound.importFailed",
            Self::TooLarge(_) => "sound.tooLarge",
        }
    }
}

/// What the decoder found before the first sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stream {
    /// The container.
    pub format: Format,
    /// Channels in the file.
    pub file_channels: u32,
    /// Channels stored after the down-mix: 1 or 2.
    pub channels: u16,
    /// Samples per second.
    pub rate: u32,
    /// Bits per sample of an uncompressed file; `None` for compressed ones.
    pub bit_depth: Option<u32>,
}

/// The decoder's account of a whole file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    /// The stream.
    pub stream: Stream,
    /// Frames decoded.
    pub frames: u64,
    /// Non-finite samples replaced by 0 (warning `sound.sampleRepaired`).
    pub repaired: bool,
    /// Packets that failed to decode and were skipped.
    pub bad_packets: u64,
}

impl Summary {
    /// Duration in seconds.
    #[must_use]
    pub fn duration(&self) -> f64 {
        self.frames as f64 / f64::from(self.stream.rate)
    }

    /// Decoded bytes of f32 samples.
    #[must_use]
    pub fn decoded_bytes(&self) -> u64 {
        self.frames.saturating_mul(u64::from(self.stream.channels)).saturating_mul(4)
    }

    /// D1: longer than an hour or larger than 2 GB decoded.
    #[must_use]
    pub fn exceeds_limit(&self) -> bool {
        self.duration() > WARN_SECONDS || self.decoded_bytes() > WARN_DECODED_BYTES
    }
}

/// Receives decoded frames, interleaved, `stream.channels` per frame.
pub trait Sink {
    /// The stream is known; called once before any frames.
    ///
    /// # Errors
    /// The sink's own failure (a cache file that cannot be written), which ends the decode.
    fn begin(&mut self, stream: &Stream) -> Result<(), DecodeError>;
    /// More frames.
    ///
    /// # Errors
    /// As [`Sink::begin`].
    fn frames(&mut self, interleaved: &[f32]) -> Result<(), DecodeError>;
}

/// Bytes shared with the decoder without a copy.
struct Shared(Arc<[u8]>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Checks the stream's numbers against the bounds.
pub(crate) fn checked(
    format: Format,
    file_channels: u32,
    rate: u32,
    bit_depth: Option<u32>,
) -> Result<Stream, DecodeError> {
    if !(MIN_RATE..=MAX_RATE).contains(&rate) {
        return Err(DecodeError::Unsupported(format!(
            "a sample rate of {rate} Hz is outside {MIN_RATE}-{MAX_RATE} Hz"
        )));
    }
    if !(1..=MAX_CHANNELS).contains(&file_channels) {
        return Err(DecodeError::Unsupported(format!("{file_channels} channels is outside 1-{MAX_CHANNELS}")));
    }
    let channels = if file_channels == 1 { 1 } else { 2 };
    Ok(Stream { format, file_channels, channels, rate, bit_depth: bit_depth.filter(|_| format.uncompressed()) })
}

/// The down-mix of one frame of `n > 2` channels to stereo (design note 1 §3 item 2). Six channels are read as 5.1 in
/// the WAVE order L, R, C, LFE, Ls, Rs: `L' = (L + kC + kLs) / (1 + 2k)`, `R'` alike, LFE dropped, `k = √½`. Any other
/// count sends odd channels (1st, 3rd, …) to the left and even ones to the right with equal weights. The sums run in
/// channel order, so the result is the same everywhere.
pub(crate) fn downmix(frame: &[f32], out: &mut Vec<f32>) {
    match frame {
        [x] => out.push(*x),
        [l, r] => {
            out.push(*l);
            out.push(*r);
        }
        [l, r, c, _lfe, ls, rs] => {
            const K: f32 = std::f32::consts::FRAC_1_SQRT_2;
            const NORM: f32 = 1.0 / (1.0 + 2.0 * K);
            out.push((l + K * c + K * ls) * NORM);
            out.push((r + K * c + K * rs) * NORM);
        }
        many => {
            let (mut sl, mut sr, mut nl, mut nr) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
            for (i, s) in many.iter().enumerate() {
                if i % 2 == 0 {
                    sl += s;
                    nl += 1.0;
                } else {
                    sr += s;
                    nr += 1.0;
                }
            }
            out.push(if nl > 0.0 { sl / nl } else { 0.0 });
            out.push(if nr > 0.0 { sr / nr } else { 0.0 });
        }
    }
}

/// Feeds frames to a sink, down-mixing, repairing non-finite samples and keeping the count against the bound.
pub(crate) struct Feeder<'a> {
    pub stream: Stream,
    pub sink: &'a mut dyn Sink,
    pub frames: u64,
    pub repaired: bool,
    frame: Vec<f32>,
    out: Vec<f32>,
}

impl<'a> Feeder<'a> {
    pub(crate) fn new(stream: Stream, sink: &'a mut dyn Sink) -> Result<Self, DecodeError> {
        sink.begin(&stream)?;
        Ok(Self { stream, sink, frames: 0, repaired: false, frame: Vec::new(), out: Vec::new() })
    }

    /// One block of `frames` frames, sample `(f, c)` at `get(c, f)`.
    pub(crate) fn block(&mut self, frames: usize, get: impl Fn(usize, usize) -> f32) -> Result<(), DecodeError> {
        let n = self.stream.file_channels as usize;
        let after = self.frames.saturating_add(frames as u64);
        let bytes = after.saturating_mul(u64::from(self.stream.channels)).saturating_mul(4);
        if bytes > MAX_DECODED_BYTES {
            return Err(DecodeError::TooLarge(format!(
                "the decoded sound passes {} GiB, the most a sound may hold",
                MAX_DECODED_BYTES >> 30
            )));
        }
        self.out.clear();
        self.out.reserve(frames * usize::from(self.stream.channels));
        for f in 0..frames {
            self.frame.clear();
            for c in 0..n {
                let s = get(c, f);
                if s.is_finite() {
                    self.frame.push(s);
                } else {
                    self.repaired = true;
                    self.frame.push(0.0);
                }
            }
            downmix(&self.frame, &mut self.out);
        }
        self.frames = after;
        self.sink.frames(&self.out)
    }
}

/// `s / 2^(bits-1)` with one rounding (through f64, exact for every integer of 32 bits or fewer).
fn int(s: i32, bits: u32) -> f32 {
    (f64::from(s) / f64::from(1_u32 << (bits - 1))) as f32
}

/// Converts and feeds one decoded buffer.
fn feed_buffer(feeder: &mut Feeder<'_>, buf: &AudioBufferRef<'_>) -> Result<(), DecodeError> {
    macro_rules! planes {
        ($b:expr, $conv:expr) => {{
            let b = $b;
            let chans = b.spec().channels.count();
            if chans != feeder.stream.file_channels as usize {
                return Err(DecodeError::Failed("the channel count changed inside the file".to_owned()));
            }
            let planes: Vec<&[_]> = (0..chans).map(|c| b.chan(c)).collect();
            feeder.block(b.frames(), |c, f| planes.get(c).and_then(|p| p.get(f)).map_or(0.0, |s| $conv(*s)))
        }};
    }
    match buf {
        AudioBufferRef::U8(b) => planes!(b, |s: u8| int(i32::from(s) - 128, 8)),
        AudioBufferRef::U16(b) => planes!(b, |s: u16| int(i32::from(s) - 32_768, 16)),
        AudioBufferRef::U24(b) => {
            planes!(b, |s: symphonia::core::sample::u24| { int(i32::try_from(s.inner()).unwrap_or(0) - 8_388_608, 24) })
        }
        AudioBufferRef::U32(b) => planes!(b, |s: u32| (f64::from(s) / 2_147_483_648.0 - 1.0) as f32),
        AudioBufferRef::S8(b) => planes!(b, |s: i8| int(i32::from(s), 8)),
        AudioBufferRef::S16(b) => planes!(b, |s: i16| int(i32::from(s), 16)),
        AudioBufferRef::S24(b) => planes!(b, |s: symphonia::core::sample::i24| int(s.inner(), 24)),
        AudioBufferRef::S32(b) => planes!(b, |s: i32| int(s, 32)),
        AudioBufferRef::F32(b) => planes!(b, |s: f32| s),
        AudioBufferRef::F64(b) => planes!(b, |s: f64| s as f32),
    }
}

/// Decodes a whole file into a sink.
///
/// # Errors
/// [`DecodeError`] with 07 §2.4's code; a panic inside the decoder is contained and answered as `sound.importFailed`.
pub fn decode_into(bytes: Arc<[u8]>, sink: &mut dyn Sink) -> Result<Summary, DecodeError> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(DecodeError::TooLarge(format!("the file is larger than {} GiB", MAX_FILE_BYTES >> 30)));
    }
    let format = Format::sniff(&bytes)
        .ok_or_else(|| DecodeError::Unsupported("the file is not a sound in a format Toontown reads".to_owned()))?;
    if format == Format::Au {
        return au::decode(&bytes, sink);
    }
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode_symphonia(format, bytes, sink)));
    run.unwrap_or_else(|_| Err(DecodeError::Failed("the sound's data could not be decoded".to_owned())))
}

/// A copy of a RIFF or FORM file whose container or chunk sizes pass the end of the file, with those sizes cut to the
/// bytes present (a recorder that never finished its header, or one that wrote 2^32 − 1 for "streaming"): the data
/// actually present is decoded, never what a header claims. `None` when every size is honest.
pub(crate) fn honest_sizes(bytes: &[u8], format: Format) -> Option<Vec<u8>> {
    let big = match format {
        Format::Wav => false,
        Format::Aiff | Format::Aifc => true,
        _ => return None,
    };
    let read = |b: &[u8], at: usize| -> Option<u32> {
        let w: [u8; 4] = b.get(at..at + 4)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(w) } else { u32::from_le_bytes(w) })
    };
    let put = |b: &mut [u8], at: usize, v: u32| {
        if let Some(w) = b.get_mut(at..at + 4) {
            w.copy_from_slice(&if big { v.to_be_bytes() } else { v.to_le_bytes() });
        }
    };
    let len = bytes.len();
    let mut fixed: Option<Vec<u8>> = None;
    let whole = u32::try_from(len.saturating_sub(8)).unwrap_or(u32::MAX);
    if read(bytes, 4)? > whole {
        put(fixed.get_or_insert_with(|| bytes.to_vec()), 4, whole);
    }
    let mut at = 12_usize;
    while at + 8 <= len {
        let size = read(bytes, at + 4)? as usize;
        let room = len - (at + 8);
        if size > room {
            put(fixed.get_or_insert_with(|| bytes.to_vec()), at + 4, u32::try_from(room).unwrap_or(u32::MAX));
            break;
        }
        at = at + 8 + size + (size & 1);
    }
    fixed
}

/// The channel count and rate a RIFF `fmt ` or an AIFF `COMM` chunk declares, checked against the bounds before the
/// decoder sees them (it does not survive a rate of 0).
pub(crate) fn header_bounds(bytes: &[u8], format: Format) -> Result<(), DecodeError> {
    let big = matches!(format, Format::Aiff | Format::Aifc);
    let tag: &[u8; 4] = match format {
        Format::Wav => b"fmt ",
        Format::Aiff | Format::Aifc => b"COMM",
        _ => return Ok(()),
    };
    let mut at = 12_usize;
    while at + 8 <= bytes.len() {
        let (Some(id), Some(size)) = (bytes.get(at..at + 4), bytes.get(at + 4..at + 8)) else { break };
        let size: [u8; 4] = size.try_into().unwrap_or_default();
        let size = if big { u32::from_be_bytes(size) } else { u32::from_le_bytes(size) } as usize;
        if id == tag {
            let body = bytes.get(at + 8..).unwrap_or_default();
            let (channels, rate) = if big {
                let ch = body.get(0..2).map(|b| u32::from(u16::from_be_bytes([b[0], b[1]])));
                (ch, body.get(8..18).and_then(extended_rate))
            } else {
                let ch = body.get(2..4).map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])));
                let rate = body.get(4..8).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
                (ch, rate)
            };
            if let (Some(c), Some(r)) = (channels, rate) {
                checked(format, c, r, None)?;
            }
            return Ok(());
        }
        at = at.saturating_add(8 + size + (size & 1));
    }
    Ok(())
}

/// The integer part of an 80-bit extended float (an AIFF sample rate); `u32::MAX` past it, 0 below 1.
fn extended_rate(b: &[u8]) -> Option<u32> {
    let exp = i32::from(u16::from_be_bytes([*b.first()?, *b.get(1)?]) & 0x7FFF);
    let mant = u64::from_be_bytes(b.get(2..10)?.try_into().ok()?);
    let shift = 16_383 + 63 - exp;
    Some(if shift >= 64 {
        0
    } else if shift < 32 {
        u32::MAX
    } else {
        u32::try_from(mant >> shift).unwrap_or(u32::MAX)
    })
}

/// The demuxer's options: encoder delay and end padding trimmed (an MP3's LAME header, an Ogg stream's last granule
/// position, an MP4 edit list), so the length is the one the file declares, not whole packets.
pub(crate) fn format_options() -> FormatOptions {
    FormatOptions { enable_gapless: true, ..FormatOptions::default() }
}

/// The decoder's part.
fn decode_symphonia(format: Format, bytes: Arc<[u8]>, sink: &mut dyn Sink) -> Result<Summary, DecodeError> {
    header_bounds(&bytes, format)?;
    let bytes = match honest_sizes(&bytes, format) {
        Some(fixed) => Arc::from(fixed),
        None => bytes,
    };
    let source = std::io::Cursor::new(Shared(bytes));
    let mss = MediaSourceStream::new(Box::new(source), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    hint.with_extension(format.hint());
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &format_options(), &MetadataOptions::default())
        .map_err(|e| match e {
            SymError::Unsupported(w) => DecodeError::Unsupported(format!("unsupported {} sound: {w}", format.name())),
            other => DecodeError::Failed(format!("the {} file could not be read: {other}", format.name())),
        })?;
    let mut reader = probed.format;
    let track = reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| DecodeError::Unsupported("the file holds no sound track".to_owned()))?;
    let track_id = track.id;
    let params = track.codec_params.clone();
    let rate = params.sample_rate.ok_or_else(|| DecodeError::Unsupported("the sample rate is unknown".to_owned()))?;
    let file_channels = params
        .channels
        .map(|c| u32::try_from(c.count()).unwrap_or(u32::MAX))
        .ok_or_else(|| DecodeError::Unsupported("the channel count is unknown".to_owned()))?;
    let stream = checked(format, file_channels, rate, params.bits_per_sample)?;
    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|e| DecodeError::Unsupported(format!("the {} codec is not one Toontown reads: {e}", format.name())))?;
    let mut feeder = Feeder::new(stream, sink)?;
    let (mut packets, mut bad) = (0_u64, 0_u64);
    loop {
        let packet = match reader.next_packet() {
            Ok(p) => p,
            // The end, or a truncated file: what was read is kept.
            Err(SymError::IoError(_) | SymError::ResetRequired) => break,
            Err(SymError::DecodeError(_)) => {
                bad += 1;
                if bad > MAX_BAD_PACKETS {
                    break;
                }
                continue;
            }
            Err(e) => return Err(DecodeError::Failed(format!("the {} file could not be read: {e}", format.name()))),
        };
        if packet.track_id() != track_id {
            continue;
        }
        packets += 1;
        match decoder.decode(&packet) {
            Ok(buf) => feed_buffer(&mut feeder, &buf)?,
            Err(SymError::DecodeError(_) | SymError::IoError(_)) => {
                bad += 1;
                if bad > MAX_BAD_PACKETS {
                    break;
                }
            }
            Err(e) => return Err(DecodeError::Failed(format!("the {} data could not be decoded: {e}", format.name()))),
        }
    }
    let total = packets + bad;
    if bad > (total / 100).min(MAX_BAD_PACKETS) {
        return Err(DecodeError::Unsupported(format!("{bad} of {total} packets could not be decoded")));
    }
    if feeder.frames == 0 {
        return Err(DecodeError::Failed("the file holds no sound".to_owned()));
    }
    Ok(Summary { stream: feeder.stream, frames: feeder.frames, repaired: feeder.repaired, bad_packets: bad })
}

/// Decoded PCM held in memory (tests, short sounds, the scene mix's sources in a test).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pcm {
    /// 1 or 2.
    pub channels: u16,
    /// Samples per second.
    pub rate: u32,
    /// Interleaved samples.
    pub samples: Vec<f32>,
}

impl Pcm {
    /// Frames held.
    #[must_use]
    pub fn frames(&self) -> u64 {
        if self.channels == 0 { 0 } else { (self.samples.len() / usize::from(self.channels)) as u64 }
    }
}

impl Sink for Pcm {
    fn begin(&mut self, stream: &Stream) -> Result<(), DecodeError> {
        self.channels = stream.channels;
        self.rate = stream.rate;
        Ok(())
    }

    fn frames(&mut self, interleaved: &[f32]) -> Result<(), DecodeError> {
        self.samples.extend_from_slice(interleaved);
        Ok(())
    }
}

/// Two sinks fed together (the cache file and the peaks, in one pass).
pub struct Tee<'a, 'b>(pub &'a mut dyn Sink, pub &'b mut dyn Sink);

impl Sink for Tee<'_, '_> {
    fn begin(&mut self, stream: &Stream) -> Result<(), DecodeError> {
        self.0.begin(stream)?;
        self.1.begin(stream)
    }

    fn frames(&mut self, interleaved: &[f32]) -> Result<(), DecodeError> {
        self.0.frames(interleaved)?;
        self.1.frames(interleaved)
    }
}

/// Decodes a whole file into memory.
///
/// # Errors
/// As [`decode_into`].
pub fn decode(bytes: Arc<[u8]>) -> Result<(Pcm, Summary), DecodeError> {
    let mut pcm = Pcm::default();
    let summary = decode_into(bytes, &mut pcm)?;
    Ok((pcm, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_convert_by_a_power_of_two() {
        assert_eq!(int(-32_768, 16), -1.0);
        assert_eq!(int(16_384, 16), 0.5);
        assert_eq!(int(i32::MIN, 32), -1.0);
        assert_eq!(int(-128, 8), -1.0);
    }

    #[test]
    fn five_one_mixes_to_stereo_without_the_lfe() {
        let mut out = Vec::new();
        downmix(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &mut out);
        let norm = 1.0 / (1.0 + 2.0 * std::f32::consts::FRAC_1_SQRT_2);
        assert_eq!(out, vec![norm, 0.0]);
        out.clear();
        downmix(&[1.0, 0.5, 1.0], &mut out);
        assert_eq!(out, vec![1.0, 0.5]);
    }

    #[test]
    fn bounds_answer_format_unsupported() {
        assert!(matches!(checked(Format::Wav, 2, 7_999, Some(16)), Err(DecodeError::Unsupported(_))));
        assert!(matches!(checked(Format::Wav, 2, 192_001, Some(16)), Err(DecodeError::Unsupported(_))));
        assert!(matches!(checked(Format::Wav, 0, 48_000, Some(16)), Err(DecodeError::Unsupported(_))));
        assert!(matches!(checked(Format::Wav, 33, 48_000, Some(16)), Err(DecodeError::Unsupported(_))));
        let s = checked(Format::Mp3, 6, 44_100, Some(16)).unwrap();
        assert_eq!((s.channels, s.bit_depth), (2, None));
    }

    #[test]
    fn what_is_not_a_sound_is_refused() {
        let e = decode(Arc::from(&b"GIF89a not a sound"[..])).unwrap_err();
        assert_eq!(e.code(), "sound.formatUnsupported");
    }
}
