# M8 design note 1: the audio engine and sync (C8.1)

Status: **approved (H-2)**; C8.1a built on it, with the readings of §11. Part: C8.1a (kernel) and C8.1b (the host's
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

## 11. As built in C8.1a (readings and deviations, for review)

- **Who decides what sounds.** The handlers only record in the session what should sound (the run with sound, a
  one-shot, nothing); `sound_engine::settle` (`crates/executor/src/sound_engine.rs`) brings the output to it after every
  call, clock tick and window report. A refused or failed call (its session rolled back) therefore never starts or
  stops a sound, and a stop by any path (Stop, the range end, a navigation, a scene change) reaches the output the same
  way. A commit during playback is noticed there too (the open project, its revision, the editor's working copy and
  the decoded sounds), and the mix is replaced from `position + 40 ms`.
- **The master clock.** While a run plays with sound, the clock thread's ticks keep their times as before but the run's
  time is the device position since the run began (`sound_engine::clock_ms`, read in `Core::playback_tick`); `advance`
  is unchanged. Frame-based playback (Force Frame Rate off) keeps one frame per tick; the audio is put back to the shown
  frame's time when it has drifted by more than a frame (from `position + 40 ms`, 5 ms fade out then in), at a presented
  frame, or at the frame shown when the window reports none (headless).
- **The device is opened lazily**: by the first `playback.start` with sound to hear or `sound.play` (each retries a
  device that refused before); a refusal is remembered so a missing device costs nothing per tick. The executor starts
  with `NullOut`; the host gives its device by `ExecutorHandle::set_audio_out` (C8.1b). `sound.deviceUnavailable` is
  told once per session, and only when there is sound to hear (a decoded sound placed in the scene, or any
  `sound.play`): a scene whose only sound is missing (the sample's `line1.wav`) plays silently without the notice.
  The message line is the window's (C8.1b); the kernel gives the warning.
- **Mute cases** as §6, with D4 read as: the effective rate equals the scene rate (a fixed rate equal to the scene's
  plays with sound).
- **One-shots** (SI-290): one sound at a time; `sound.play` stops the picture's playback; a missing sound is silent with
  `sound.assetMissing`; loops wrap at sample level inside `[fromFrame, toFrame]`.
- **Scrubbing** sends a slice for a current-frame change in the same scene not made by playback, while nothing plays;
  a slice not yet started is replaced, one sounding plays out first and the new one follows it.
- **Peaks** live in the per-user cache beside the PCM (`<sha256>.ttpk`), not in the package's `cache/peaks/`: the persist
  crate has no writer for derived package entries, and 10 MED-06 readers work without them. Writing them into the
  package waits for that writer (named in the handoff).
- **Reads** (SI-286) of placements and elements use the 48 kHz renderer (not the source rate as design note 2 §5 first
  said), so a read and playback measure the same samples.
- **AU** µ-law and A-law are decoded by our own G.711 tables (`decode/au.rs`), not the decoder library's PCM codecs.
- **D1** (`sound.tooLarge`): past an hour or 2 GB decoded the import is refused unless `allowLarge` (07 line 859: the
  confirmation becomes the parameter), not imported with a warning as §3 item 5's table first said.
- **Disabled** elements (D11) are those switched off in the Exposure Sheet (`visibleInXsheet: false`); hidden ones are
  those not shown in the scene. Locked ones are heard; `sound.import` passes over a locked current sound element and
  places the sound on a new element.
- **Gapless lengths** (after the handoff, H-11): the demuxer trims encoder delay and end padding (`enable_gapless`), in
  the decode and in the probe's packet count, so a sound's length is the one its file declares (an Ogg stream's last
  granule position, an MP3's LAME header, an MP4 edit list), not whole packets. The CC0 Ogg clip showed the difference:
  165,120 frames decoded against the 165,000 its last page declares. WAV, AIFF, AU and FLAC are unchanged.
- **Round 1 fixes** (`reviews/M8-C8.1a-review-r1-static.md`, `-headless.md`; H-14, H-15):
  - *Preparations* (C81A-R1S-01, the choice the ruling left to me): a preparation is **kept whole until its own call
    takes it or returns**, never dropped for its size or for later callers, so a call made through the handle never
    reads, hashes or decodes its file on the document thread. No streaming: the caller has already read the file whole
    to hash and decode it, so keeping the entry adds nothing, and the entries are as many as the callers waiting (each
    discards its own). Dry runs are prepared too. Only a call with no preparation (a step of a batch, a call without a
    handle) prepares its file in the handler.
  - *Cache files of two processes* (C81A-R1S-02): temporary names carry the process id and are created exclusively;
    a move into place that fails while the installed file verifies (another process installed the same sound first)
    counts as success.
  - *The folder's bound* (C81A-R1S-03) applies after each cache write (never to the sound just written) and when a
    project opens (on a thread of its own), keeping the open project's sounds.
  - *The limiter's ceiling* (C81A-R1S-04) is the largest `f32` below 1: in `f32` the curve rounds to 1 from about
    `|x| = 2^24`, and an infinite or overflowing input has `u` infinite.
  - *One-shots* (C81A-R1S-05) are forgotten once they have sounded to their end (rendered to their last sample and
    heard up to it), or at once when no device can sound them.
  - *Reads* (C81A-R1S-07): `sound.waveform.get` and `sound.silence.list` run off the document thread on a copy of the
    session (G-31's offload list), look at the call's budget every 64 blocks, and read a long bucket 65,536 frames at
    a time instead of whole.
  - *AU probe* (C81A-R1H-01): the duration comes from the header's data offset and declared size against the whole
    file's size (the unknown marker or a size past the end: the file ends the data).
- **Not built in C8.1a:** the M4A decode test (no clip with a clear licence under 50 KB: Q7; MP3 and Ogg Vorbis are
  tested on CC0 clips since H-11, `c81a_licensed_clips`); the device and
  its receipt (C8.1b); continuous scrubbing (the editor's, C8.1b); §3 item 6's timing of a 60-minute WAV and a 10-minute
  MP3 import and the job with progress it may call for: not measured in C8.1a (open in the handoff).

## 12. As built in C8.1b (readings and deviations, for review)

- **The device** (`desktop/src-tauri/src/audio/device.rs`; `cpal` 0.18.2 and `rtrb` 0.4.1, Windows and macOS targets
  only; `cargo deny` passes, and the headless program's tree has neither): the default output device, shared mode,
  32-bit float (the default configuration, or a float one at the default rate), the device's rate and channel count
  (mono gets `(L + R) / 2`; channels past two are silent). Three threads: the executor's feeder queues 48 kHz blocks
  into `tt_audio::staging::Staging` (pure, unit-tested: replacement from a frame, the one resampler to the device's
  rate, silence after an underrun keeps the frames aligned); a pump thread every 2 ms keeps the lock-free ring one and a
  half device requests ahead (at least 10 ms), with silence for what is not queued in time; the callback only copies
  from the ring and counts. An empty ring plays silence and is counted (`DeviceOut::underruns`).
- **Deviation, the ring's floor (C81B-R1S-04, H-23).** §6 keeps the ring one and a half device requests ahead; the
  pump keeps at least 10 ms as well (`device.rs` `fill_target`, unit-tested). Measured reason: the pump's 2 ms sleep is
  2.5 ms at the median on the reference machine, 3.8 ms at p99, 8.0 ms at p99.9 and 14.8 ms at most, so one and a half
  small requests run dry when a turn is late. The pump loop against a device timed by spinning on the monotonic clock,
  20 s at 48 kHz (`device.rs` `small_requests_need_the_floor`, run with `--ignored`; asserted at 128 frames):

  | Device request | One and a half requests alone | With the 10 ms floor |
  |---|---|---|
  | 128 frames (2.7 ms) | 1,830 of 7,497 callbacks short (24 %) | 0 of 7,497 |
  | 256 frames (5.3 ms) | 8 of 3,747 | 5 of 3,747 |
  | 480 frames (10 ms) | 0 of 1,997 | 0 of 1,997 |

  At requests of 10 ms or more (the reference output asks for 480 frames) the floor changes nothing: the ring holds
  one and a half requests, and the device's lead (§12, SI-285) is unchanged. Below about 7 ms a request, the ring holds
  10 ms, which lengthens the lead by at most 10 ms less one and a half requests.
- **The position** is the callback's frame count, interpolated by the monotonic clock from the instant its first frame
  is heard (callback time plus the latency the library reports, `tt_audio::staging::heard_frame`), held at the end of
  what the callback took, never moving back (a sequence lock: the callback never waits).
- **Deviation, the lead** (`AudioOut::lead`, new, default 0): what the ring and the device's buffer hold is past
  `position()` but can no longer change. A program therefore begins at `position + lead` and the run's clock reads zero
  until that frame is heard (the picture waits for the sound, about 50 ms on the workstation, rather than the sound's
  first 50 ms being lost); a commit and a re-position are cut at `position + max(40 ms, lead)`, a scrub slice no
  earlier than the lead. Measured on the workstation's USB output at 48 kHz: lead median 50 ms, p95 56 ms (a 15 ms ring
  and the 32 ms the library reports); the position against the wall clock: -3.5 ms over 2 s.
- **Device lost** (`AudioOut::lost`, new): the library's "device not available", "host unavailable" and "stream
  invalidated" errors. At the next call, tick or window report the stream is closed, the program forgotten (the run goes
  on on its thread's clock) and `sound.deviceUnavailable` is shown once per session on the message line
  (`ui.message.shown`, outside a command). A later `playback.start` or `sound.play` tries the device again.
- **The clock with sound (SI-281's receipt).** The first receipt failed Force Frame Rate off (p95 31 ms against
  20.85 ms) and dropped about 30 % of the frames with it on: the clock thread ticked at the frame period through a timed
  channel wait, which wakes up to about 16 ms late on Windows and has no fixed phase against the device. Changed:
  - a run started to play with sound ticks every 5 ms (`playback::FAST_PERIOD_MS`), and the clock thread waits on the
    channel only until 16 ms before a tick is due, then sleeps the rest precisely;
  - frame-based playback (Force Frame Rate off) with the audio clock shows the next frame once the sound has reached it
    (`playback::Heard`, from `sound_engine::run_heard`), one frame a tick, and ends at the range end once the sound has
    passed it; without the audio clock a fast clock steps once a frame period, as the frame-period clock did;
  - the sound is put back to the shown frame only when it is more than a frame outside that frame's span: inside the
    next frame is the 5 ms before the picture follows, not drift (`sound_engine::drifted`).
  Tests: `commands::playback::tests` (the rule, simulated times), `sound_engine::tests` (drift, the frame of a sample),
  `c81b_output::frame_based_playback_with_sound_follows_the_heard_frame` (the capture output); each fails with its part
  reverted. Receipt (`reviews/evidence/M8-C8.1b/sync/`): every presented frame heard inside its span on both core types.

