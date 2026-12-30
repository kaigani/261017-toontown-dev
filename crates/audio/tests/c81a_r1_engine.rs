#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

#[allow(dead_code, reason = "fixture writers")]
mod common;
use std::sync::Arc;
use tt_audio::{decode, probe::probe};

#[test]
fn integer_extremes_and_container_variants() {
    for bits in [8_u16, 16, 24, 32] {
        let half = 1_i64 << (bits - 1);
        let samples = [(-half) as i32, -1, 0, 1, (half - 1) as i32];
        let (pcm, _) = decode::decode(Arc::from(common::wav(&samples, 1, 48_000, bits))).unwrap();
        let want: Vec<f32> = samples.iter().map(|s| (f64::from(*s) / half as f64) as f32).collect();
        assert_eq!(pcm.samples, want, "bits {bits}");
    }
    let samples = [-32768, -12345, -1, 0, 1, 12345, 32767, 0];
    let want: Vec<f32> = samples.iter().map(|s| *s as f32 / 32768.0).collect();
    let payload: Vec<u8> = samples.iter().flat_map(|s| (*s as i16).to_be_bytes()).collect();
    for file in [
        common::aiff(&samples, 1, 44_100, None),
        common::aiff(&samples, 1, 44_100, Some(b"NONE")),
        common::aiff(&samples, 1, 44_100, Some(b"sowt")),
        common::au(3, &payload, 1, 44_100),
        common::flac(&samples, 1, 44_100),
    ] {
        assert_eq!(decode::decode(Arc::from(file)).unwrap().0.samples, want);
    }
}

#[test]
fn g711_all_codes_against_segment_tables() {
    let codes: Vec<u8> = (0..=255).collect();
    let mu_base = [0, 132, 396, 924, 1980, 4092, 8316, 16764];
    let a_base = [8, 264, 528, 1056, 2112, 4224, 8448, 16896];
    for encoding in [1, 27] {
        let pcm = decode::decode(Arc::from(common::au(encoding, &codes, 1, 8_000))).unwrap().0;
        for code in 0..=255_u8 {
            let x = if encoding == 1 { !code } else { code ^ 0x55 };
            let segment = usize::from((x >> 4) & 7);
            let step = if encoding == 1 { 8 << segment } else { 16 << segment.saturating_sub(1) };
            let magnitude = if encoding == 1 { mu_base[segment] } else { a_base[segment] } + i32::from(x & 15) * step;
            let negative = if encoding == 1 { x & 128 != 0 } else { x & 128 == 0 };
            let want = if negative { -magnitude } else { magnitude } as f32 / 32768.0;
            assert_eq!(pcm.samples[usize::from(code)], want, "encoding {encoding}, code {code}");
        }
    }
}

#[test]
fn rates_channels_and_repairs() {
    for rate in [8_000, 44_100, 96_000, 192_000] {
        for channels in [1_u16, 2, 3, 6, 7] {
            let samples = vec![8192; usize::from(channels) * 20];
            let pcm = decode::decode(Arc::from(common::wav(&samples, channels, rate, 16))).unwrap().0;
            assert_eq!(pcm.rate, rate);
            assert_eq!(pcm.channels, channels.min(2));
            assert!(pcm.samples.iter().all(|s| (*s - 0.25).abs() < 1e-6));
        }
    }
    for rate in [0, 1, 7_999, 192_001, 1_000_000_000] {
        assert_eq!(
            decode::decode(Arc::from(common::wav(&[0; 8], 1, rate, 16))).unwrap_err().code(),
            "sound.formatUnsupported"
        );
    }
    assert_eq!(
        decode::decode(Arc::from(common::wav(&[0; 66], 33, 8_000, 16))).unwrap_err().code(),
        "sound.formatUnsupported"
    );
    let (pcm, summary) =
        decode::decode(Arc::from(common::wav_f32(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.25], 1, 48_000)))
            .unwrap();
    assert_eq!(pcm.samples, [0.0, 0.0, 0.0, 0.25]);
    assert!(summary.repaired);
}

#[test]
fn header_only_gigabyte_wave() {
    let mut header = common::wav(&[], 2, 48_000, 16);
    let data = 1_u32 << 30;
    header[4..8].copy_from_slice(&(data + 36).to_le_bytes());
    header[40..44].copy_from_slice(&data.to_le_bytes());
    let begin = std::time::Instant::now();
    let p = probe(Arc::from(header), u64::from(data) + 44).unwrap();
    assert!(begin.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!((p.stream.channels, p.stream.rate, p.stream.bit_depth), (2, 48_000, Some(16)));
    assert_eq!(p.duration, f64::from(data) / 4.0 / 48_000.0);
    assert_eq!(p.file_size, u64::from(data) + 44);
    assert!(p.exceeds_limit());
}

#[test]
fn au_header_respects_annotation_offset_and_declared_data_length() {
    // 100 bytes of annotations, 8000 linear16 samples, then non-audio trailer.
    let mut head = common::au(3, &[], 1, 8_000);
    head[4..8].copy_from_slice(&124_u32.to_be_bytes());
    head[8..12].copy_from_slice(&16_000_u32.to_be_bytes());
    head.resize(124, 0);
    let p = probe(Arc::from(head), 124 + 16_000 + 200).unwrap();
    assert_eq!(p.duration, 1.0, "note 1 section 3.1: duration from the header");
}

#[test]
fn hostile_seeded_tails_and_truncations() {
    let file = common::wav(&vec![1234; 1000], 1, 8_000, 16);
    let check = |b: Vec<u8>| {
        let start = std::time::Instant::now();
        if let Err(e) = decode::decode(Arc::from(b)) {
            assert!(["sound.formatUnsupported", "sound.importFailed", "sound.tooLarge"].contains(&e.code()));
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    };
    for percent in 0..100 {
        check(file[..file.len() * percent / 100].to_vec());
    }
    let mut seed = 123456789_u64;
    for n in 0..500 {
        let mut b = file[..44].to_vec();
        for _ in 0..n {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            b.push(seed as u8);
        }
        check(b);
    }
}

#[test]
fn peaks_every_bucket_and_short_tail() {
    let samples: Vec<i32> = (0..603).flat_map(|i| [i - 300, 300 - i]).collect();
    let mut builder = tt_audio::peaks::PeaksBuilder::default();
    decode::decode_into(Arc::from(common::wav(&samples, 2, 48_000, 16)), &mut builder).unwrap();
    let peaks = builder.finish();
    for (i, bucket) in peaks.buckets.iter().enumerate() {
        let values: Vec<f32> =
            samples.as_chunks::<2>().0.iter().skip(i / 2 * 256).take(256).map(|s| s[i % 2] as f32 / 32768.0).collect();
        assert_eq!(bucket.frames as usize, values.len());
        assert_eq!(bucket.min, values.iter().copied().fold(f32::INFINITY, f32::min));
        assert_eq!(bucket.max, values.iter().copied().fold(f32::NEG_INFINITY, f32::max));
        assert_eq!(bucket.sum_sq, values.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>());
    }
}

#[test]
fn limiter_against_formula() {
    let k = 10_f64.powf(-1.0 / 20.0);
    for x in [0.5_f32, k as f32, 0.95, 1.0, 4.0, -4.0] {
        let a = f64::from(x.abs());
        let u = (a - k) / (1.0 - k);
        let want = if a <= k { f64::from(x) } else { f64::from(x.signum()) * (k + (1.0 - k) * u / (1.0 + u)) };
        assert!((f64::from(tt_audio::limiter::limit(x)) - want).abs() < 1e-6);
    }
}

#[test]
fn mixer_hand_values_and_piece_identity() {
    use tt_audio::{
        decode::Pcm,
        envelope::EnvPoint,
        mixer::{Mix, Voice, render_raw},
    };
    let source = Arc::new(Pcm { channels: 1, rate: 48_000, samples: vec![0.25; 48_000] });
    let mut voice = Voice {
        start_frame: 3,
        stop_frame: 20,
        in_point: 0.125,
        out_point: 0.375,
        loops: 2,
        volume: -50.0,
        envelope: vec![
            EnvPoint { time: 0.125, left: 0.0, right: 1.0 },
            EnvPoint { time: 0.25, left: 1.0, right: 0.0 },
            EnvPoint { time: 0.375, left: 0.0, right: 1.0 },
        ],
        source,
    };
    for volume in [-50.0, 100.0] {
        voice.volume = volume;
        let mix = Mix { fps: 24.0, voices: vec![voice.clone()] };
        for (at, level) in [
            (0, 0.0),
            (3999, 0.0),
            (4000, 0.0),
            (7000, 0.5),
            (10000, 1.0),
            (13000, 0.5),
            (16000, 0.0),
            (19000, 0.5),
            (28000, 0.0),
        ] {
            let mut out = [0.0; 2];
            render_raw(&mix, at, &mut out);
            let want = 0.25 * level * (1.0 + volume as f32 / 100.0);
            assert!((out[0] - want).abs() < 1e-6 && out[0] == out[1], "at {at}: {out:?} vs {want}");
        }
    }
    voice.envelope.clear();
    let mut voices = vec![voice.clone(); 3];
    for (v, rate) in voices.iter_mut().zip([44_100, 22_050, 44_100]) {
        v.source = Arc::new(Pcm { channels: 1, rate, samples: (0..rate).map(|i| (i % 71) as f32 / 300.0).collect() });
    }
    let mix = Mix { fps: 24.0, voices };
    let mut whole = vec![0.0; 9602];
    render_raw(&mix, 5000, &mut whole);
    for size in [1, 3, 441, 480, 4801] {
        let mut parts = vec![0.0; whole.len()];
        for (i, chunk) in parts.chunks_mut(2 * size).enumerate() {
            render_raw(&mix, 5000 + (i * size) as u64, chunk);
        }
        assert_eq!(parts, whole, "piece {size}");
    }
}
