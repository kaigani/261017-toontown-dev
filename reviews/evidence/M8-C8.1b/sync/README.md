# M8 C8.1b: A/V sync receipt (SI-281)

The diagnostics release build (`pnpm --dir desktop tauri build --no-bundle --config
src-tauri/tauri.diagnostics.conf.json -- --locked -j 6`), run by `scripts/sync-receipt.ps1`. It was pinned to the
performance cores and then the efficiency cores (F-39), each run in a fresh application with its own user folder.

The workstation's default output was "Speakers (Realtek USB Audio)", shared mode, 48 kHz, 32-bit float. The sample
project's scene runs at 23.976 fps. The material was a generated click track: 65 s of silence with a 2 ms click each
second. Each case played for 60 s. At every frame the Timeline presented, the receipt sampled the mix sample the
device was sounding.

The bound (SI-281 interim, H-2): the distance from the presented frame's span is p95 at most 20.85 ms (half a frame)
and p99 at most 41.7 ms (one frame), with sound measured at 95 % or more of the presented frames.

The files are `sync-pcores.json` and `sync-ecores.json`. In this first passing pair the core type is in the file name
only; the report records it as `cores` from the final-head receipt on.

| Cores | Case | Presented (of 1438) | With sound | Distance p95 / p99 / max | Sound past the frame's start p1 / p50 / p99 | Device lead p50 | Underruns | Result |
|---|---|---|---|---|---|---|---|---|
| P | cold, Force Frame Rate on | 1431 | 1431 | 0 / 0 / 0 ms | 3.8 / 13.0 / 23.2 ms | 50.4 ms | 0 | ok |
| P | warm, Force Frame Rate on | 1437 | 1437 | 0 / 0 / 0 ms | 4.1 / 13.0 / 22.9 ms | 50.8 ms | 0 | ok |
| P | warm, Force Frame Rate off | 1437 | 1437 | 0 / 0 / 0 ms | 4.0 / 12.9 / 23.2 ms | 50.8 ms | 0 | ok |
| E | cold, Force Frame Rate on | 1431 | 1431 | 0 / 0 / 0 ms | 6.1 / 14.3 / 24.0 ms | 50.8 ms | 0 | ok |
| E | warm, Force Frame Rate on | 1437 | 1437 | 0 / 0 / 0 ms | 6.3 / 14.1 / 24.0 ms | 50.5 ms | 0 | ok |
| E | warm, Force Frame Rate off | 1437 | 1437 | 0 / 0 / 0 ms | 6.1 / 14.3 / 24.1 ms | 50.4 ms | 0 | ok |

How to read it:

- **Distance.** Zero means the sound was inside the presented frame's span. The span runs from the frame's first mix
  sample to the next frame's first, as in `tt_audio::scrub::frame_span`.
- **Sound past the frame's start.** At presentation the sound had been in the frame for 4 to 24 ms. That is the 5 ms
  tick plus the window's present time, with the picture never ahead of the sound.
- **Another reading.** If "the frame's time" is taken as its first sample rather than its span, the p99 here is
  24.1 ms, within one frame. The receipt reports p95 for that reading from the final-head run on.

## Before the fix

The same build without the C8.1b clock change was run at 13:24 and 13:27 local time on 2026-12-30.

- **Force Frame Rate off failed** on both core types: distance p95 31.4 ms on P (31.2 ms on E), against the 20.85 ms
  bound.
- **Force Frame Rate on presented only 971 to 1065 frames of 1438.** The clock ticked at the frame period through a
  timed wait about 16 ms coarse, so frames were dropped.

The cause and the change are in `reviews/M8-design-audio-engine.md` §12 ("The clock with sound").
