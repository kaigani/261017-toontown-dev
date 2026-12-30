//! Real files from encoders we do not have (M8 C8.1a follow-up, H-11): an MP3 and an Ogg Vorbis clip, each a few
//! seconds of speech under CC0 from Wikimedia Commons (`tests/fixtures/test-only-assets.json` names the source, the
//! author and the SHA-256). They decode through the library decoders with the numbers the files declare, probe alike,
//! hold sound (not silence, nothing outside full scale, nothing non-finite) and answer a code when cut short. The M4A
//! clip is a gap: no clip with a clear licence under 50 KB was found (`reviews/M8-open-questions.md`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

use std::sync::Arc;

use sha2::{Digest, Sha256};
use tt_audio::decode::{self, Pcm, Summary};
use tt_audio::format::Format;
use tt_audio::probe::probe;

const MP3: &[u8] = include_bytes!("../../../tests/fixtures/audio/cc0-hesternal.mp3");
const OGG: &[u8] = include_bytes!("../../../tests/fixtures/audio/cc0-karlstad.ogg");

fn sha(d: &[u8]) -> String {
    Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect()
}

fn decoded(file: &[u8]) -> (Pcm, Summary) {
    decode::decode(Arc::from(file.to_vec())).unwrap()
}

/// The decoded samples are sound: finite, within full scale, and loud enough somewhere to be speech, with quiet ends.
fn is_sound(pcm: &Pcm, what: &str) {
    assert!(pcm.samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{what}: a sample outside full scale");
    let peak = pcm.samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
    assert!(peak > 0.1, "{what}: peak {peak}");
    // RMS over 10 ms windows: the loudest window is well above the quietest (speech over a recording's noise floor, not steady noise).
    let window = (pcm.rate as usize / 100) * usize::from(pcm.channels);
    let rms: Vec<f32> = pcm
        .samples
        .chunks(window)
        .filter(|c| c.len() == window)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    let loud = rms.iter().fold(0.0_f32, |m, r| m.max(*r));
    let quiet = rms.iter().fold(f32::MAX, |m, r| m.min(*r));
    assert!(loud > 5.0 * quiet.max(1e-6), "{what}: loudest window {loud}, quietest {quiet}");
}

#[test]
fn the_fixtures_are_the_files_the_register_names() {
    assert_eq!(sha(MP3), "89229e9b3e21d2a7fad407b10988ad8aa6c701a99c6a1c5802cd0b1b1fbd8976");
    assert_eq!(sha(OGG), "2caba23657940bc72e12432df1806d1453f48164e0bb2fed2940a56f0e9e8d3a");
    assert_eq!(Format::sniff(MP3), Some(Format::Mp3));
    assert_eq!(Format::sniff(OGG), Some(Format::Ogg));
}

#[test]
fn an_mp3_decodes_and_probes_alike() {
    let (pcm, summary) = decoded(MP3);
    assert_eq!(summary.stream.format, Format::Mp3);
    // The first frame header: MPEG-1 Layer III, sample-rate index 1 (48 kHz), channel mode 3 (mono).
    assert_eq!((pcm.channels, pcm.rate, summary.stream.bit_depth), (1, 48_000, None));
    assert_eq!(summary.stream.file_channels, 1);
    assert!(!summary.repaired);
    assert_eq!(summary.bad_packets, 0);
    assert_eq!(pcm.frames(), summary.frames);
    is_sound(&pcm, "mp3");
    // The probe counts packets without decoding: the same length to within one MPEG frame (1,152 samples).
    let p = probe(Arc::from(MP3.to_vec()), MP3.len() as u64).unwrap();
    assert_eq!((p.stream.format, p.stream.channels, p.stream.rate), (Format::Mp3, 1, 48_000));
    assert!(
        (p.duration - summary.duration()).abs() <= 1_152.0 / 48_000.0,
        "probe {} decode {}",
        p.duration,
        summary.duration()
    );
    assert!(summary.duration() > 0.5 && summary.duration() < 3.0, "{}", summary.duration());
}

#[test]
fn an_ogg_vorbis_file_decodes_and_probes_alike() {
    let (pcm, summary) = decoded(OGG);
    assert_eq!(summary.stream.format, Format::Ogg);
    assert_eq!((pcm.channels, summary.stream.bit_depth), (1, None));
    // The identification header: one channel at 100,000 samples per second (inside the 8 to 192 kHz bound).
    assert_eq!(pcm.rate, 100_000);
    assert!(!summary.repaired);
    assert_eq!(summary.bad_packets, 0);
    is_sound(&pcm, "ogg");
    // The last page's granule position is 165,000 samples: 1.65 s, the length Commons reads too.
    assert_eq!(summary.frames, 165_000);
    assert!((summary.duration() - 1.65).abs() < 0.01, "{}", summary.duration());
    let p = probe(Arc::from(OGG.to_vec()), OGG.len() as u64).unwrap();
    assert_eq!((p.stream.format, p.stream.channels, p.stream.rate), (Format::Ogg, 1, 100_000));
    assert!((p.duration - summary.duration()).abs() < 0.01, "probe {} decode {}", p.duration, summary.duration());
}

#[test]
fn real_files_cut_short_answer_a_code() {
    for (name, file) in [("mp3", MP3), ("ogg", OGG)] {
        for pct in 0..100 {
            let cut = &file[..file.len() * pct / 100];
            let code = match decode::decode(Arc::from(cut.to_vec())) {
                Ok((pcm, _)) => {
                    assert!(pcm.samples.iter().all(|s| s.is_finite()), "{name} cut at {pct}%");
                    "ok"
                }
                Err(e) => e.code(),
            };
            assert!(
                ["ok", "sound.formatUnsupported", "sound.importFailed"].contains(&code),
                "{name} cut at {pct}%: {code}"
            );
            let _ = probe(Arc::from(cut.to_vec()), cut.len() as u64);
        }
    }
}
