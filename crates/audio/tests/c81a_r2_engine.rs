#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
#[allow(dead_code, reason = "shared fixture writers")]
mod common;
use std::sync::Arc;
use tt_audio::{
    decode,
    limiter::limit,
    mixer::{Mix, Voice, render},
    probe::probe,
};

#[test]
fn own_short_ima_block() {
    // Predictor 1000, index 0. Codes 4,12 increase the index by two.
    // Steps 7,9,11,13,16,19,23,28; delta=step+(step>>3).
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&17_u16.to_le_bytes());
    fmt.extend_from_slice(&1_u16.to_le_bytes());
    fmt.extend_from_slice(&8000_u32.to_le_bytes());
    fmt.extend_from_slice(&7111_u32.to_le_bytes());
    fmt.extend_from_slice(&8_u16.to_le_bytes());
    fmt.extend_from_slice(&4_u16.to_le_bytes());
    fmt.extend_from_slice(&2_u16.to_le_bytes());
    fmt.extend_from_slice(&9_u16.to_le_bytes());
    let mut block = 1000_i16.to_le_bytes().to_vec();
    block.extend_from_slice(&[0, 0, 0xc4, 0xc4, 0xc4, 0xc4]);
    let bytes = common::riff_chunks(&[(b"fmt ", &fmt), (b"fact", &9_u32.to_le_bytes()), (b"data", &block)]);
    let pcm = decode::decode(Arc::from(bytes)).unwrap().0;
    let expected: Vec<_> =
        [1000_i16, 1007, 997, 1009, 995, 1013, 992, 1017, 986].iter().map(|v| f32::from(*v) / 32768.0).collect();
    assert_eq!(pcm.samples, expected);
}

#[test]
fn limiter_powers_and_sixty_four_voices() {
    let mut previous = 0.0;
    for x in (0..128).map(|p| 2.0_f32.powi(p)).chain([f32::MAX, f32::INFINITY]) {
        let y = limit(x);
        assert!(y >= previous && y < 1.0, "{x}: {y} after {previous}");
        assert_eq!(limit(-x), -y);
        previous = y;
    }
    let source = Arc::new(decode::Pcm { channels: 1, rate: 48_000, samples: vec![1.0; 1000] });
    let voice = Voice {
        start_frame: 1,
        stop_frame: 1,
        in_point: 0.0,
        out_point: 1000.0 / 48000.0,
        loops: 1,
        volume: 0.0,
        envelope: vec![],
        source,
    };
    let mut out = [0.0; 200];
    render(&Mix { fps: 24.0, voices: vec![voice; 64] }, 10, &mut out);
    assert!(out.iter().all(|v| *v > 0.99 && *v < 1.0));
}

#[test]
fn au_offset_and_size_matrix() {
    for offset in [24_u32, 124] {
        for size in [16000_u32, 8000, 32000, u32::MAX] {
            let mut head = common::au(3, &[], 1, 8000);
            head[4..8].copy_from_slice(&offset.to_be_bytes());
            head[8..12].copy_from_slice(&size.to_be_bytes());
            let available = 16000_u64;
            let expected = u64::from(size).min(available) as f64 / 16000.0;
            assert_eq!(probe(Arc::from(head), u64::from(offset) + available).unwrap().duration, expected);
        }
    }
}

#[test]
fn six_channel_individual_impulses() {
    let q = 0.5_f64.sqrt();
    let norm = 1.0 / (1.0 + 2.0 * q);
    for channel in 0..6 {
        let mut samples = vec![0; 6 * 16];
        samples[channel] = 16384;
        let pcm = decode::decode(Arc::from(common::wav(&samples, 6, 48000, 16))).unwrap().0;
        let (left, right) = match channel {
            0 => (1.0, 0.0),
            1 => (0.0, 1.0),
            2 => (q, q),
            3 => (0.0, 0.0),
            4 => (q, 0.0),
            _ => (0.0, q),
        };
        assert!((f64::from(pcm.samples[0]) - 0.5 * norm * left).abs() < 1e-7);
        assert!((f64::from(pcm.samples[1]) - 0.5 * norm * right).abs() < 1e-7);
        assert!(pcm.samples[2..].iter().all(|v| *v == 0.0));
    }
}

#[test]
fn hostile_non_wave_containers() {
    let mut files = Vec::new();
    let aiff = common::aiff(&[123; 32], 1, 8000, None);
    for frames in [1_u32, 1000000] {
        let mut b = aiff.clone();
        b[22..26].copy_from_slice(&frames.to_be_bytes());
        files.push(b);
    }
    let mut chunks = aiff.clone();
    let junk = b"JUNK\0\0\0\0".repeat(10000);
    chunks.splice(12..12, junk);
    let len = chunks.len() as u32 - 8;
    chunks[4..8].copy_from_slice(&len.to_be_bytes());
    files.push(chunks);
    let mut bad = common::au(3, &[0; 64], 1, 8000);
    bad[4..8].copy_from_slice(&999_u32.to_be_bytes());
    files.push(bad);
    let mut zero = aiff;
    zero[20..22].copy_from_slice(&0_u16.to_be_bytes());
    files.push(zero);
    files.push(common::au(3, &[0; 64], 0, 8000));
    let mut flac = common::flac(&[123; 64], 1, 8000);
    // STREAMINFO's last 36 packed bits are the total sample claim.
    flac[21] |= 15;
    flac[22..26].fill(255);
    files.push(flac);
    for bytes in files {
        let start = std::time::Instant::now();
        match decode::decode(Arc::from(bytes)) {
            Ok((pcm, _)) => assert!(pcm.frames() <= 64),
            Err(e) => assert!(["sound.formatUnsupported", "sound.importFailed", "sound.tooLarge"].contains(&e.code())),
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }
}
