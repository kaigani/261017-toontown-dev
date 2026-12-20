//! The audio engine end to end (M8 C8.1a; design note 1 §10, H-2): every format we can write decodes sample by sample
//! and probes alike; hostile files answer their codes within a memory bound; the cache file and the peaks are built in
//! the decoding pass; one mixed block's SHA-256 is pinned, so both systems (CI) render the same samples.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use std::alloc::System;
use std::sync::Arc;

use proptest::prelude::*;
use sha2::{Digest, Sha256};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use tt_audio::decode::{self, DecodeError, Pcm, Tee};
use tt_audio::envelope::EnvPoint;
use tt_audio::format::Format;
use tt_audio::mixer::{Mix, Voice, render};
use tt_audio::pcm_store::PcmCache;
use tt_audio::peaks::PeaksBuilder;
use tt_audio::probe::probe;
use tt_audio::source::Source;

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(v: Vec<u8>) -> Arc<[u8]> {
    Arc::from(v)
}

fn decoded(file: &[u8]) -> Result<(Pcm, decode::Summary), DecodeError> {
    decode::decode(bytes(file.to_vec()))
}

/// Decodes `file` and checks every sample against `want` (integers of `bits` bits), the stream's numbers and the probe.
fn check(file: &[u8], want: &[i32], bits: u32, channels: u16, rate: u32, format: Format, depth: Option<u32>) {
    let (pcm, summary) = decoded(file).unwrap_or_else(|e| panic!("{format:?}: {e}"));
    assert_eq!(summary.stream.format, format);
    assert_eq!((pcm.channels, pcm.rate, summary.stream.bit_depth), (channels, rate, depth), "{format:?}");
    assert_eq!(pcm.samples.len(), want.len(), "{format:?} sample count");
    for (i, (got, s)) in pcm.samples.iter().zip(want).enumerate() {
        assert_eq!(*got, common::as_f32(*s, bits), "{format:?} sample {i}");
    }
    let p = probe(bytes(file.to_vec()), file.len() as u64).unwrap();
    assert_eq!((p.stream.channels, p.stream.rate, p.stream.bit_depth), (channels, rate, depth), "{format:?} probe");
    let frames = want.len() / usize::from(channels);
    assert!((p.duration - frames as f64 / f64::from(rate)).abs() < 1e-9, "{format:?} probe duration {}", p.duration);
    assert!(!p.exceeds_limit());
}

#[test]
fn wave_integer_and_float_samples_decode_exactly() {
    for (bits, rate) in [(8_u16, 8_000_u32), (16, 44_100), (24, 48_000), (32, 96_000)] {
        let s = common::signal(3_000, 2, u32::from(bits));
        check(&common::wav(&s, 2, rate, bits), &s, u32::from(bits), 2, rate, Format::Wav, Some(u32::from(bits)));
    }
    let f: Vec<f32> = common::signal(2_000, 1, 24).iter().map(|s| common::as_f32(*s, 24)).collect();
    let (pcm, summary) = decoded(&common::wav_f32(&f, 1, 22_050)).unwrap();
    assert_eq!(pcm.samples, f);
    assert!(!summary.repaired);
}

#[test]
fn ima_adpcm_decodes_to_what_its_encoder_predicted() {
    let s = common::signal(1_017 * 4, 1, 16);
    let (file, want) = common::wav_ima_adpcm(&s, 22_050);
    let (pcm, summary) = decoded(&file).unwrap();
    assert_eq!(summary.stream.bit_depth, None, "ADPCM is compressed");
    assert_eq!(pcm.samples.len(), want.len());
    for (got, w) in pcm.samples.iter().zip(&want) {
        assert_eq!(*got, common::as_f32(*w, 16));
    }
}

#[test]
fn aiff_and_aiff_c_decode_exactly() {
    let s = common::signal(2_500, 2, 16);
    check(&common::aiff(&s, 2, 44_100, None), &s, 16, 2, 44_100, Format::Aiff, Some(16));
    check(&common::aiff(&s, 2, 32_000, Some(b"NONE")), &s, 16, 2, 32_000, Format::Aifc, Some(16));
    check(&common::aiff(&s, 2, 32_000, Some(b"sowt")), &s, 16, 2, 32_000, Format::Aifc, Some(16));
}

#[test]
fn au_mu_law_and_linear_decode_by_g711_and_by_powers_of_two() {
    let s = common::signal(1_000, 1, 16);
    let payload: Vec<u8> = s.iter().flat_map(|v| (*v as i16).to_be_bytes()).collect();
    check(&common::au(3, &payload, 1, 11_025), &s, 16, 1, 11_025, Format::Au, Some(16));
    // µ-law: the bytes 0x00..=0xFF decode to G.711's values.
    let law: Vec<u8> = (0..=255).collect();
    let (pcm, _) = decoded(&common::au(1, &law, 1, 8_000)).unwrap();
    assert_eq!(pcm.samples[0x80], 32_124.0 / 32_768.0);
    assert_eq!(pcm.samples[0xFF], 0.0);
}

#[test]
fn flac_verbatim_frames_decode_exactly() {
    let s = common::signal(5_000, 2, 16);
    check(&common::flac(&s, 2, 48_000), &s, 16, 2, 48_000, Format::Flac, None);
}

#[test]
fn six_channels_mix_down_to_stereo_once() {
    let mut s = Vec::new();
    for _ in 0..100 {
        s.extend_from_slice(&[16_384, 0, 0, 32_767, 0, 0]);
    }
    let (pcm, summary) = decoded(&common::wav(&s, 6, 48_000, 16)).unwrap();
    assert_eq!((summary.stream.file_channels, pcm.channels), (6, 2));
    let norm = 1.0 / (1.0 + 2.0 * std::f32::consts::FRAC_1_SQRT_2);
    assert_eq!(pcm.samples[0], 0.5 * norm);
    assert_eq!(pcm.samples[1], 0.0);
}

#[test]
fn non_finite_samples_become_zero_and_are_reported() {
    let f = [0.5, f32::NAN, f32::INFINITY, -0.25];
    let (pcm, summary) = decoded(&common::wav_f32(&f, 1, 8_000)).unwrap();
    assert_eq!(pcm.samples, vec![0.5, 0.0, 0.0, -0.25]);
    assert!(summary.repaired);
}

#[test]
fn the_cache_file_and_the_peaks_come_from_one_pass() {
    let dir = std::env::temp_dir().join(format!("tt-c81a-cache-{}", std::process::id()));
    let cache = PcmCache::new(dir.clone());
    let s = common::signal(10_000, 2, 16);
    let file = common::wav(&s, 2, 44_100, 16);
    let sha = hex(&Sha256::digest(&file));
    let mut writer = cache.writer(&sha).unwrap();
    let mut peaks = PeaksBuilder::default();
    let summary = decode::decode_into(bytes(file.clone()), &mut Tee(&mut writer, &mut peaks)).unwrap();
    writer.finish().unwrap();
    let peaks = peaks.finish();
    assert_eq!((summary.frames, peaks.frames, peaks.len()), (10_000, 10_000, 40));
    let pcm = cache.open(&sha).unwrap();
    let (mem, _) = decoded(&file).unwrap();
    let mut back = vec![0.0; 20_000];
    pcm.read(0, &mut back);
    assert_eq!(back, mem.samples);
    let first = peaks.range(0, 0, 256).unwrap();
    let want = mem.samples.iter().step_by(2).take(256).fold(f32::INFINITY, |m, s| m.min(*s));
    assert_eq!(first.min, want);
    let _ = std::fs::remove_dir_all(&dir);
}

// ----- hostile files ---------------------------------------------------------------------------------------------------

/// Runs a decode and a probe of `file`, answers the decode's code (`ok` on success), and bounds what they allocate.
fn hostile(file: &[u8]) -> &'static str {
    let region = Region::new(GLOBAL);
    let code = match decoded(file) {
        Ok(_) => "ok",
        Err(e) => e.code(),
    };
    let _ = probe(bytes(file.to_vec()), file.len() as u64);
    let used = region.change().bytes_allocated as u64;
    assert!(used < (64 << 20) + (file.len() as u64) * 32, "allocated {used} bytes for a {}-byte file", file.len());
    code
}

fn fixtures() -> Vec<(&'static str, Vec<u8>)> {
    let s = common::signal(4_000, 2, 16);
    let m = common::signal(4_068, 1, 16);
    let payload: Vec<u8> = s.iter().flat_map(|v| (*v as i16).to_be_bytes()).collect();
    vec![
        ("wav", common::wav(&s, 2, 44_100, 16)),
        ("adpcm", common::wav_ima_adpcm(&m, 22_050).0),
        ("aiff", common::aiff(&s, 2, 44_100, None)),
        ("aifc", common::aiff(&s, 2, 44_100, Some(b"sowt"))),
        ("au", common::au(3, &payload, 2, 44_100)),
        ("flac", common::flac(&s, 2, 44_100)),
    ]
}

#[test]
fn files_truncated_at_every_percent_answer_a_code() {
    for (name, file) in fixtures() {
        for pct in 0..100 {
            let cut = file.len() * pct / 100;
            let code = hostile(&file[..cut]);
            assert!(
                ["ok", "sound.formatUnsupported", "sound.importFailed"].contains(&code),
                "{name} cut at {pct}%: {code}"
            );
        }
    }
}

#[test]
fn lying_sizes_are_not_believed() {
    let s = common::signal(1_000, 1, 16);
    let mut file = common::wav(&s, 1, 8_000, 16);
    // The data chunk's size: larger than the file, then 2^32 − 1.
    let at = file.windows(4).position(|w| w == b"data").unwrap() + 4;
    for size in [1_000_000_u32, u32::MAX] {
        file[at..at + 4].copy_from_slice(&size.to_le_bytes());
        let (pcm, _) = decoded(&file).unwrap();
        assert_eq!(pcm.frames(), 1_000, "data size {size}");
        let p = probe(bytes(file.clone()), file.len() as u64).unwrap();
        assert!(p.duration <= 1_000.0 / 8_000.0 + 1e-9, "probe believed {size}: {}", p.duration);
    }
    // An AU whose declared size passes the file.
    let payload: Vec<u8> = s.iter().flat_map(|v| (*v as i16).to_be_bytes()).collect();
    let mut au = common::au(3, &payload, 1, 8_000);
    au[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(decoded(&au).unwrap().0.frames(), 1_000);
    au[8..12].copy_from_slice(&9_999_999_u32.to_be_bytes());
    assert_eq!(decoded(&au).unwrap().0.frames(), 1_000);
}

#[test]
fn impossible_numbers_are_refused_with_their_code() {
    let s = common::signal(100, 1, 16);
    for rate in [0_u32, 1, 7_999, 192_001, 1_000_000_000] {
        assert_eq!(hostile(&common::wav(&s, 1, rate, 16)), "sound.formatUnsupported", "rate {rate}");
    }
    let wide = common::signal(10, 33, 16);
    assert_eq!(hostile(&common::wav(&wide, 33, 8_000, 16)), "sound.formatUnsupported");
    assert_ne!(hostile(&common::wav(&[], 0, 8_000, 16)), "ok");
    let payload = vec![0_u8; 64];
    assert_eq!(hostile(&common::au(3, &payload, 0, 8_000)), "sound.formatUnsupported");
    assert_eq!(hostile(&common::au(3, &payload, 33, 8_000)), "sound.formatUnsupported");
    assert_eq!(hostile(&common::au(3, &payload, 1, 1_000_000_000)), "sound.formatUnsupported");
    assert_eq!(hostile(&common::au(99, &payload, 1, 8_000)), "sound.formatUnsupported");
    let mut far = common::au(3, &payload, 1, 8_000);
    far[4..8].copy_from_slice(&1_000_000_u32.to_be_bytes());
    assert_eq!(hostile(&far), "sound.importFailed");
}

#[test]
fn a_riff_of_ten_thousand_chunks_decodes_its_data() {
    let s = common::signal(500, 1, 16);
    let data: Vec<u8> = s.iter().flat_map(|v| (*v as i16).to_le_bytes()).collect();
    let mut fmt = Vec::new();
    for v in [1_u16, 1] {
        fmt.extend_from_slice(&v.to_le_bytes());
    }
    fmt.extend_from_slice(&8_000_u32.to_le_bytes());
    fmt.extend_from_slice(&16_000_u32.to_le_bytes());
    fmt.extend_from_slice(&2_u16.to_le_bytes());
    fmt.extend_from_slice(&16_u16.to_le_bytes());
    let junk = [0_u8; 2];
    let mut chunks: Vec<(&[u8; 4], &[u8])> = vec![(b"fmt ", &fmt)];
    chunks.extend(std::iter::repeat_n((b"junk", &junk[..]), 10_000));
    chunks.push((b"data", &data));
    let code = hostile(&common::riff_chunks(&chunks));
    assert!(["ok", "sound.formatUnsupported", "sound.importFailed"].contains(&code), "{code}");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    #[test]
    fn random_bytes_after_a_valid_header_never_stop_the_engine(kind in 0_usize..6, tail in proptest::collection::vec(any::<u8>(), 0..4_096)) {
        let (_, file) = fixtures().swap_remove(kind);
        let mut f = file[..file.len().min(64)].to_vec();
        f.extend(tail);
        let code = hostile(&f);
        prop_assert!(["ok", "sound.formatUnsupported", "sound.importFailed", "sound.tooLarge"].contains(&code));
    }
}

// ----- the mix, pinned -------------------------------------------------------------------------------------------------

fn source(frames: usize, channels: u16, rate: u32) -> Arc<dyn Source> {
    let samples = common::signal(frames, usize::from(channels), 16).iter().map(|s| common::as_f32(*s, 16)).collect();
    Arc::new(Pcm { channels, rate, samples })
}

fn scene() -> Mix {
    let a = source(48_000, 2, 48_000);
    let b = source(44_100, 1, 44_100);
    let c = source(30_000, 2, 22_050);
    let env = vec![EnvPoint { time: 0.0, left: 0.2, right: 1.0 }, EnvPoint { time: 0.4, left: 1.0, right: 0.3 }];
    Mix {
        fps: 24.0,
        voices: vec![
            Voice {
                start_frame: 1,
                stop_frame: 30,
                in_point: 0.0,
                out_point: 1.0,
                loops: 1,
                volume: 50.0,
                envelope: env,
                source: a,
            },
            Voice {
                start_frame: 4,
                stop_frame: 48,
                in_point: 0.1,
                out_point: 0.35,
                loops: 6,
                volume: -20.0,
                envelope: vec![],
                source: b,
            },
            Voice {
                start_frame: 10,
                stop_frame: 40,
                in_point: 0.0,
                out_point: 1.2,
                loops: 1,
                volume: 50.0,
                envelope: vec![],
                source: c,
            },
        ],
    }
}

fn block_sha(mix: &Mix, from: u64, n: usize) -> String {
    let mut out = vec![0.0_f32; 2 * n];
    render(mix, from, &mut out);
    let mut h = Sha256::new();
    for s in &out {
        h.update(s.to_le_bytes());
    }
    hex(&h.finalize())
}

/// The pinned SHA-256 of mix samples 9,600-19,199 of [`scene`] (H-2: the same on both systems; CI runs both).
const PINNED: &str = "9a4a93e61214568e9789d3c8f5314a6acd1c3855cad1f71d3f12633fd3227dc1";

#[test]
fn one_mixed_block_has_the_pinned_sha256() {
    let mix = scene();
    let sha = block_sha(&mix, 9_600, 9_600);
    assert_eq!(sha, block_sha(&scene(), 9_600, 9_600), "a second render differs");
    assert_eq!(sha, PINNED);
}
