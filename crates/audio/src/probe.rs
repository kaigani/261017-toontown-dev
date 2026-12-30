//! `sound.asset.probe` (07 §15.2; design note 1 §3 item 1): a file's format from its header, without decoding the
//! samples. The duration is the header's frame count, bounded by what the file can hold for uncompressed formats; when
//! the header has none (MP3 without one), the packets are counted without decoding them, reading at most 64 MiB, and
//! the rest is estimated from the file's size.

use std::sync::Arc;

use symphonia::core::codecs::CODEC_TYPE_NULL;
use symphonia::core::errors::Error as SymError;
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::decode::{self, DecodeError, Stream, au};
use crate::format::Format;

/// Most bytes of packets counted when the header gives no length.
pub const SCAN_BYTES: u64 = 64 << 20;

/// What a probe finds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    /// The stream.
    pub stream: Stream,
    /// Duration in seconds.
    pub duration: f64,
    /// The file's size.
    pub file_size: u64,
}

impl Probe {
    /// D1: longer than an hour or larger than 2 GB decoded.
    #[must_use]
    pub fn exceeds_limit(&self) -> bool {
        let bytes = self.duration * f64::from(self.stream.rate) * f64::from(self.stream.channels) * 4.0;
        self.duration > decode::WARN_SECONDS || bytes > decode::WARN_DECODED_BYTES as f64
    }
}

struct Shared(Arc<[u8]>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Probes the first bytes of a file (`head`, at least its header; the caller reads at most [`SCAN_BYTES`] more) whose
/// whole size is `file_size`.
///
/// # Errors
/// As decoding: `sound.formatUnsupported`, `sound.importFailed`, `sound.tooLarge`.
pub fn probe(head: Arc<[u8]>, file_size: u64) -> Result<Probe, DecodeError> {
    if file_size > decode::MAX_FILE_BYTES {
        return Err(DecodeError::TooLarge(format!("the file is larger than {} GiB", decode::MAX_FILE_BYTES >> 30)));
    }
    let format = Format::sniff(&head)
        .ok_or_else(|| DecodeError::Unsupported("the file is not a sound in a format Toontown reads".to_owned()))?;
    if format == Format::Au {
        let (stream, frames) = au::probe(&head)?;
        let frame_bytes = u64::from(stream.bit_depth.unwrap_or(8) / 8) * u64::from(stream.file_channels);
        let frames = if (head.len() as u64) < file_size {
            frames.max(file_size.saturating_sub(24) / frame_bytes.max(1))
        } else {
            frames
        };
        return Ok(Probe { stream, duration: frames as f64 / f64::from(stream.rate), file_size });
    }
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| probe_symphonia(format, head, file_size)));
    run.unwrap_or_else(|_| Err(DecodeError::Failed("the sound's header could not be read".to_owned())))
}

/// The frame count of an AIFF's `COMM` chunk.
fn aiff_frames(bytes: &[u8], format: Format) -> Option<u64> {
    if !matches!(format, Format::Aiff | Format::Aifc) {
        return None;
    }
    let mut at = 12_usize;
    while at + 8 <= bytes.len() {
        let id = bytes.get(at..at + 4)?;
        let size = u32::from_be_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        if id == b"COMM" {
            return Some(u64::from(u32::from_be_bytes(bytes.get(at + 10..at + 14)?.try_into().ok()?)));
        }
        at = at.checked_add(8 + size + (size & 1))?;
    }
    None
}

fn probe_symphonia(format: Format, head: Arc<[u8]>, file_size: u64) -> Result<Probe, DecodeError> {
    let read = head.len() as u64;
    decode::header_bounds(&head, format)?;
    let comm = aiff_frames(&head, format);
    let head = match decode::honest_sizes(&head, format) {
        // Only the sizes of a file wholly in `head` are cut: a head that stops early is not a lying file.
        Some(fixed) if read >= file_size => Arc::from(fixed),
        _ => head,
    };
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(Shared(head))), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    hint.with_extension(format.hint());
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &decode::format_options(), &MetadataOptions::default())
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
    let (track_id, params) = (track.id, track.codec_params.clone());
    let rate = params.sample_rate.ok_or_else(|| DecodeError::Unsupported("the sample rate is unknown".to_owned()))?;
    let file_channels = params
        .channels
        .map(|c| u32::try_from(c.count()).unwrap_or(u32::MAX))
        .ok_or_else(|| DecodeError::Unsupported("the channel count is unknown".to_owned()))?;
    let stream = decode::checked(format, file_channels, rate, params.bits_per_sample)?;
    let frames = match params.n_frames {
        Some(n) => {
            // AIFF's own frame count (the decoder counts the sound chunk's offset fields as samples).
            let n = comm.map_or(n, |c| n.min(c));
            // A declared length past what the file can hold is not believed (uncompressed formats only).
            match stream.bit_depth {
                Some(bits) if format.uncompressed() => {
                    n.min(file_size / (u64::from(bits.div_ceil(8)) * u64::from(file_channels)).max(1))
                }
                _ => n,
            }
        }
        None => {
            let (mut frames, mut bytes) = (0_u64, 0_u64);
            while bytes < SCAN_BYTES {
                match reader.next_packet() {
                    Ok(p) if p.track_id() == track_id => {
                        // What the decoder keeps of the packet (delay and padding trimmed).
                        frames += p.dur.saturating_sub(u64::from(p.trim_start()) + u64::from(p.trim_end()));
                        bytes += p.data.len() as u64;
                    }
                    Ok(_) | Err(SymError::DecodeError(_)) => {}
                    Err(_) => break,
                }
            }
            if bytes > 0 && read < file_size { (frames as f64 * file_size as f64 / read as f64) as u64 } else { frames }
        }
    };
    Ok(Probe { stream, duration: frames as f64 / f64::from(rate), file_size })
}
