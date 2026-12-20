# M8 design note 1: the audio engine and sync (C8.1)

Status: **sent for approval before code** (brief, "design note first"). Part: C8.1a (kernel) and C8.1b (the host's
device and clock). Companion: design note 2, `M8-design-sound-kernel.md` (the commands and the document rules).
Line numbers are of `spec/07_sound_lipsync.md` unless another file is named.

## 1. What the spec asks

| Requirement | Where |
|---|---|
| Decode WAV (PCM 8/16/24/32 int, 32 float, ADPCM), AIFF/AIFF-C, MP3, M4A/AAC, AU µ-law, the audio of a movie; SHOULD more; cross-platform, offline | 100-117; 09 line 599 (FLAC, Ogg Vorbis, AU as SHOULD) |
| Mono and stereo; more channels down-mixed to stereo; 8-96 kHz kept | 114-115 |
| Codes `sound.formatUnsupported`, `.importFailed`, `.tooLarge` (warning, D1), `.deviceUnavailable` (once a session), `.assetMissing` (once an open) | 119-127 |
| Bytes copied unchanged; identical content stored once; unique names; written at save with progress; unused removed at save | 129-137; 10 MED-01, MED-04 |
| Waveform cache: min/max per bucket per channel, beside each asset, background with progress, drawn when available | 138-140; D13 line 1036; 10 MED-06 |
| Mix: every audible placement: offset, in/out, loops, envelope, volume, stop-frame cut; protected from wrap-around (D5: soft limiter at −1 dBFS) | 319-324; 1028 |
| Hidden or disabled muted, locked audible | 325; D11 |
| Audio is the master clock; force frame rate drops frames, otherwise the picture lags and the audio re-positions at each displayed frame | 326-327 |
| Playback rate other than the scene rate mutes | 328; D4 |
| Loops restart audio with picture; the playback range limits audio | 329-330 |
| Frame scrubbing `[t, t+1/fps)`, ≈ 5 ms fades, stale requests dropped; continuous scrubbing in the editor | 336-343 |
| One-shot playback; any other playback or *stop all sounds* (cancel key) stops one-shots | 345-351; D12 |
| Envelope linear, held at the ends, mono uses left; volume gain `1 + v/100` | 446-463; D2 |
| Determinism of waveform summaries and silence | 871-872 |
| Sound toggles per user (playback on, scrubbing off, waveforms on) | 311-315 |

## 2. Crate boundaries

- `tt-audio` (engine, no device, no UI): decode, probe, PCM store, resampler, peaks, envelope and gain, mixer, limiter,
  silence, scrub slices, the `AudioOut` trait with a null sink and (dev-only, `test-hooks`) a capture sink, and `num`
  (deterministic `log10` for dB values, no `std` transcendental in any result).
- `tt-executor`: commands, the session's audio state, the one clock (M5's `playback.rs`), the feeder thread.
- `desktop/src-tauri/src/audio/`: the only code that links the output library (`cpal`): the device, its callback and the
  device position. The headless program never links it; a test reads `cargo tree -p toontown-headless` (the M7 lesson
  of `sysinfo` and `shell32.dll`).

## 3. Decode, probe and store

1. **Probe** (`sound.asset.probe`, also the first step of an import): reads the container header only, never the whole
   file: format, channels, bit depth (`null` for compressed formats), sample rate, duration (from the header, or by a
   packet scan for MP3 without a header, bounded to 64 MiB read), file size, `exceedsLimit` (D1).
2. **Decode** (`symphonia` with `wav, aiff, pcm, adpcm, mp3, aac, isomp4, flac, vorbis, ogg`; `au.rs` reads the Sun/NeXT
   container and hands µ-law/A-law/linear samples to the decoder's PCM codecs): to f32 interleaved at the source rate.
   Channels > 2 are down-mixed to stereo by fixed ITU-style weights (L, R, C, LFE dropped, Ls, Rs; other layouts: odd
   channels to the left, even to the right, equal weights), applied once at decode, so the stored PCM is mono or stereo.
   Integer samples convert by `s / 2^(bits-1)` exactly. Non-finite float samples become 0 and the import warns
   `sound.sampleRepaired` (an SI-282 interim code inside `warnings[]`).
3. **Store**: the original bytes are copied into the blob store as `media/<assetId>.<ext>` (MED-01) after their SHA-256
   is compared with every sound asset's `sha256`: equal → the existing asset is reused (`reusedAsset: true`). The asset
   record (10 §4.16) holds `name` (made unique among assets), `kind: "sound"`, `mediaType`, `storage: "embedded"`,
   `entry`, `size`, `sha256`, `importedAt`, `sourcePath`. `info` is derived (10 line 271): read from the bytes' header
   when the project opens and kept in the session, never stored twice.
4. **Decoded PCM** lives in a per-user cache folder (`<per-user data>/cache/pcm/<sha256>.ttpcm`): a 64-byte header
   (magic, version, channels, rate, frames, SHA-256 of the source bytes) and f32 little-endian frames. It is read with
   ordinary seek-and-read calls (no memory map, so no `unsafe`) through a block cache of 64 KiB blocks held in memory up
   to 64 MiB (least recently used; admission refused past the bound, never exceeded). The folder is bounded (4 GiB, H-2;
   oldest first, never an asset of the open project). A missing or corrupt cache file is rebuilt from the blob.
   Headless uses the same folder (the persist crate's per-user data directory), or a temporary one under `test-hooks`.
5. **Bounds** (F-127; SI-282 records them):

   | Size | Bound | Past it |
   |---|---|---|
   | sample rate | 8,000 to 192,000 Hz | `sound.formatUnsupported` |
   | channels in the file | 1 to 32 | `sound.formatUnsupported` |
   | duration / decoded size (f32) | warning past 60 min or 2 GB (D1); hard bound 4 GiB decoded | warning `sound.tooLarge` unless `allowLarge`; past the hard bound `sound.tooLarge` as an error even with `allowLarge` |
   | declared data size vs bytes present | a declared size past the file is not believed: frames are counted from data actually decoded | — |
   | file size | 8 GiB | `sound.tooLarge` |
   | packets decoded with an error | 1 % or 1,000, whichever is fewer | `sound.formatUnsupported` |

   Every allocation is sized from data already read, never from a header's claim.
6. **Off the document thread** (F-134, G-11): an import is prepared on the caller's thread before its request reaches
   the document thread, as `colour.palette.import` does (`PreparedImports`): probe, hash, decode, PCM file, peaks. The
   document thread only adds the record and the placement. When the preparation can pass 100 ms on the plan's largest
   fixture, the window runs the import as a job with progress and Cancel (the kernel command stays an action as spec A
   declares; the window's progress window reads the preparation's progress through the host). Measured at C8.1a:
   60-minute stereo 48 kHz WAV, 10-minute MP3.

## 4. The waveform cache (D13, MED-06)

- Per asset, per channel, per bucket of 256 source frames: `min` (f32), `max` (f32), `sumSq` (f64). The last bucket
  holds the rest. Built while decoding, in the same pass.
- Kept in memory per open asset (60 minutes of stereo at 48 kHz: 675,000 buckets × 2 × 16 bytes = 21.6 MB), counted with
  the block cache against one bound (128 MiB for peaks; past it, peaks of the least recently used asset are dropped and
  read again from the package's cache entry or rebuilt).
- Written at save to `cache/peaks/<assetId>.ttpk` (a small binary file with the asset's SHA-256, so a stale entry is
  recognised); a reader works without it (MED-06): on open, missing or stale entries are rebuilt in the background and
  `sound.waveform.ready {assetId}` follows each.
- **What the peaks are for:** the window's pictures (Timeline, Exposure Sheet, editor) and `sound.waveform.get
  {assetId, bucketSeconds}` when `bucketSeconds` is a multiple of 256 frames' duration. Everything an agent reads per
  frame is computed from the PCM itself (design note 2 §5), so one answer does not depend on whether the cache exists.

## 5. Gain, the mixer and the limiter

- **One renderer.** `tt-audio::mixer::render(doc_snapshot, scene, from_sample, n, out)` writes 48,000 Hz stereo f32. Per
  audible placement in its element's order, in 07's order (line 322): source position from the start frame (frame `f`
  starts at `(f−1)/fps`), the in/out window and loops (line 91's modulo), the envelope (linear between points, held
  before the first and after the last; mono sources take `left` for both outputs), volume `1 + v/100`, silence after the
  stop frame's end `(stopFrame)/fps` (scene time, 1-based). Sources at another rate are resampled to 48 kHz by one
  polyphase windowed-sinc filter (32 taps, 256 phases, coefficients built once with our own deterministic `sin`/Bessel
  in `tt-audio::num`), so the mix is bit-identical on both systems.
- **Summation order** is fixed: elements by column order, placements by start frame; f32 accumulation in that order.
- **Limiter (D5).** Stateless soft knee per sample: `|x| ≤ k` passes with `k = 10^(−1/20)` (a constant); above it
  `y = sign(x)·(k + (1−k)·u/(1+u))`, `u = (|x|−k)/(1−k)`, which never reaches full scale. Rational only, no lookahead, so
  any block renders the same samples wherever it starts. An export's hard clip is M10's.
- **Audibility (D11):** hidden or disabled (`enabled: false`) sound elements are skipped; locked are rendered.
- **Media elements' sounds** (line 321) join the sum in C8.3a through the same renderer.
- **Cost bound.** Rendering is O(samples × audible placements); the feeder (§6) renders 20 ms blocks; the bound is 25 %
  of a block's duration at 32 audible placements on a release build, pinned (budget table of the plan §10).

## 6. Output, the feeder and the one clock

- **`AudioOut`** (trait in `tt-audio::output`): `start(rate_hint) -> Result<Stream, Unavailable>`, `position()` (frames
  the device has played, after its reported output latency), `push(block)`, `flush_after(position)`, `stop()`. Three
  implementations: the host's device (C8.1b), `NullOut` (always unavailable), `CaptureOut` (`test-hooks` only: accepts
  every block, records it with its sample position, and advances `position()` only when the test says so: a simulated
  device clock).
- **The executor's audio session** (`crates/executor/src/audio.rs`, new): the output given by the host at start
  (`ExecutorHandle::set_audio_out`; headless and tests without it get `NullOut`), the per-user switches, the one-shot
  playbacks and the **feeder thread**. The feeder holds a snapshot of the document (by reference count) and renders ahead
  of the device's position: at most 150 ms queued. A commit during playback (allowed, 09 line 208) hands the feeder the
  new snapshot; it flushes what is queued past `position + 40 ms` and renders from there, so an edit is heard within
  about 40 ms without a gap.
- **Master clock (line 326).** M5's clock thread posts ticks carrying "the time since the run began" (`playback.rs`
  `clock_thread`). When a run starts with sound playback on, the device available and the effective rate equal to the
  scene rate (D4), the run's time source becomes `position() / rate` instead of the thread's monotonic clock; `advance`
  (pure, already tested with simulated times) is unchanged. Force Frame Rate on: frames passed are dropped (M5's rule).
  Off: the picture lags; at each displayed frame (the window's presentation report) the feeder re-positions the audio
  to that frame's scene time (line 327), with a 5 ms fade at the jump.
- **Mute cases:** sound playback off, rate ≠ scene rate (D4), no device: the run uses the thread's clock as in M5 and
  nothing is rendered.
- **Loops and the range (lines 329-330):** a wrap of the picture flushes and renders from the range start; the feeder
  never renders past the range end.
- **No device (line 126):** `sound.deviceUnavailable` is told once per session (the message line, and in `warnings[]` of
  the first `playback.start` or `sound.play` that meets it); import and editing work; `sound.settings.get` reports
  `deviceAvailable: false`. A device lost during playback: the run continues on the thread's clock, the same notice once.
- **The device (host, C8.1b):** default output device, shared mode, f32, the device's rate; the host converts 48 kHz to it
  with the same resampler when they differ (only the device's copy, never an agent-visible result). The callback only
  copies from a lock-free single-producer ring (`rtrb`, MIT OR Apache-2.0) and counts frames; an underrun plays silence
  and is counted. Its position is the callback's frame count, interpolated by the monotonic clock between callbacks and
  less the latency the library reports.

## 7. Sync, measured (SI-281)

- The spec has no figure. **Interim:** at every presented frame, `|device position − that frame's scene time|` ≤ half
  a frame at the scene rate and ≤ 22 ms, p95 over 60 s; p99 ≤ one frame.
- **CI (no device, D-45):** the capture sink with a simulated device clock that the test advances; the clock's ticks then
  come from it, and the test checks that each displayed frame is the one `advance` derives from that position, that the
  feeder's blocks carry the samples of those frames, and that a lagging picture re-positions the audio. No wall clock.
- **Workstation receipt:** release build, pinned to P- and E-cores (`scripts/pinned-receipt.ps1`), cold and warm, on
  the plan's sample scene with a click track; the host records `(present time, device position, frame)` triples;
  summary JSON under `reviews/evidence/M8-C8.1b/`.
- **A person's check** (`reviews/manual/M8/C8.1-sound-playback.md`): a clap fixture in sync with a flash frame by eye
  and ear on both systems.

## 8. Scrubbing and one-shot playback

- **Frame scrubbing (lines 338-341):** with sound playback and scrubbing on, each current-frame change in the Timeline
  (any source but playback itself) sends one slice: the mix of `[t, t+1/fps)` with 5 ms raised-cosine fades from a
  table; a newer change replaces a slice not yet started (one pending slot). Latency target SI-285: ≤ 50 ms p95.
- **Continuous scrubbing (line 342, §9.4):** the editor sends the pointer's time; the feeder plays 40 ms windows around
  it, the same fades, the newest wins.
- **One-shot (`sound.play`):** placement, element mix, asset or scene mix, from/to frames, loop; a `playbackId`;
  `sound.stop {playbackId}` or `{all:true}`. Any `playback.start` and any new `sound.play` stop the others (D12); Esc in
  the window sends `sound.stop {all:true}` when a one-shot plays (the keymap's cancel binding, D12). With no device the
  call answers a `playbackId` and warns `sound.deviceUnavailable` once; nothing plays.

## 9. State ownership

| State | Owner |
|---|---|
| Asset records, placements | document |
| Asset `info`, peaks, decoded PCM | derived (session memory, package `cache/`, per-user cache) |
| Sound playback / scrubbing / waveforms switches | per-user settings, the preferences store (`sound.playback`, `sound.scrubbing`, `sound.waveforms` keys, SI-282 names them since 01 §7.3 has none) |
| Device status, one-shots, feeder | executor session |

## 10. Tests, all deterministic

- **Decode:** one fixture per format and sample type. WAV, AIFF, AIFF-C, AU and FLAC (verbatim subframes) are written at
  test time by our own small writers, so nothing is committed for them. MP3, M4A/AAC and Ogg Vorbis need an encoder we
  do not have and may not borrow from programs on this machine: tiny clips (under 50 KB each) under a public-domain or
  CC0 dedication, recorded in `tests/fixtures/test-only-assets.json` with licence, source and SHA-256 (ADR-0003 rule 7);
  if none with a clear licence is found, that format's decode test waits for a ruling and the gap is named in the
  handoff. Each decoded result is checked by SHA-256 of the PCM and, for written fixtures, sample by sample.
- **Hostile files:** truncated at every 1 % of the file, lying chunk sizes (larger than the file, 2^32−1), zero
  channels, 0 Hz, 1 Hz and 10^9 Hz rates, 33 channels, NaN/inf floats, a RIFF of 10,000 chunks, an AU with a header
  offset past the end; a property test of random bytes after a valid header. None stops the engine; each answers its
  code. Memory measured by the allocator in the hostile suite (`stats_alloc`, as `tt-io`'s decode fuzz does).
- **Mixer:** golden SHA-256 of mixed blocks for a fixed scene; equality of a block rendered whole and in 1-, 7-, 480- and
  4,800-sample pieces; envelope and volume against hand-computed samples; the limiter's curve at the knee and above;
  muting rules; resampler against an analytic sine within 1e-4.
- **Clock:** the capture sink with the simulated device clock (§7); D4; loops and range; force frame rate on and off.
- **Determinism:** the same document mixes to the same SHA-256 in a second run, after save and reopen in a new process,
  and against the committed goldens on both systems (CI).
- **Headless graph:** no output library in `toontown-headless`'s dependency tree.
