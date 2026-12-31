# M8 C8.1b: the mixer budget and the import timings (plan §10, F-134)

`crates/executor/examples/c81b_budgets.rs`, built with `cargo build --release -p tt-executor --example c81b_budgets` and
run by `scripts/pinned-receipt.ps1`. It ran pinned to the performance cores and then to the efficiency cores (F-39); the
worse of the two is compared with each bound. The report records the core type as `cores`.

The current pair is `c81b-budgets-pcores.json` and `c81b-budgets-ecores.json`, run on 2026-12-30 on the working tree
after `5959ba8a`, with the mixer change described below. The pair from before that change is in
`archive/before-mixer-change/`.

## The mixer at 32 audible placements

The feeder renders 10 ms blocks (480 samples at 48 kHz) and keeps 150 ms queued. The engineering bound is that a block
renders in at most a quarter of its own duration (2.5 ms) at p99, so the device stays fed with room for everything else.

The material is 2,000 consecutive blocks of 32 voices: 16 stereo sources at 44.1 kHz (resampled) and 16 mono at 48 kHz,
each with a three-point envelope, a volume and three loops. `samplesDigest` hashes every rendered sample's bits.

| Cores | Render p50 / p99 / max | p99 share of the block | Bound | Result |
|---|---|---|---|---|
| P | 0.80 / 0.84 / 1.32 ms | 8.4 % | ≤ 25 % | ok |
| E | 1.61 / 2.03 / 5.21 ms | 20.3 % | ≤ 25 % | ok |

### Before the mixer change

The first pinned run gave p99 1.22 ms on the performance cores and **3.34 ms (33 %) on the efficiency cores, over the
bound**. A second run of the same build gave 3.89 ms on E.

Three changes brought it under the bound, each leaving every sample's bits unchanged. The digest was
`5f4fbaf756c88ad7` before and after each change.

1. **The source window.** It read 8,192 frames into a newly allocated buffer for every voice in every block. It now
   reads the frames the block needs: the block's length at the source rate, plus the filter's taps. The test
   `mixer::tests::a_block_reads_its_own_frames_of_each_source` fails with the old window: 8,192 frames read for 441.
2. **The voice's timing.** Its start, end, segment and played length are worked out once per block rather than at
   every sample, with the same expressions.
3. **The resampler.** For a stereo source the 32 interpolated coefficients are computed once per sample rather than
   once per channel. The output-rate conversion in `staging.rs` uses the same function.

The pinned timings of the mixer alone, before and after:

| Build | P p99 | E p99 |
|---|---|---|
| before | 1.20 ms | 3.89 ms |
| after changes 1 and 2 | 1.01 ms | 2.26 ms |
| after all three (two runs) | 0.84, 0.83 ms | 2.14, 1.88 ms |

## An import's preparation (F-134)

This is the plan's largest material, imported through `sound.asset.import`. That is the same preparation as
`sound.import` (read, hash, probe, decode into the per-user PCM cache), without a placement.

- **Cold:** the sound is not yet in that cache. Each run uses its own executor and its own temporary cache.
- **Warm:** the sound is imported a second time, so the same file is found by its hash.

| Cores | 60-minute stereo 48 kHz WAV (691 MB) cold / warm | 10-minute MP3 (7.2 MB) cold / warm |
|---|---|---|
| P | 2,931 / 696 ms | 430 / 13 ms |
| E | 7,270 / 985 ms | 743 / 19 ms |

Each figure is over F-134's 100 ms except the warm MP3. So the window shows a busy indicator with the preparation's
progress and a Cancel button (`busy.progress`, from `request_progress`), and Cancel stops the preparation. The 10-minute
MP3 is the CC0 clip in `tests/fixtures/audio/cc0-hesternal.mp3`, repeated 491 times. The WAV is generated.
