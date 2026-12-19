# M8 design note 3: the lip-sync detector and its model (C8.2a)

Status: **sent for approval before code** (brief). The window's parts (the Lip-sync panel, the Exposure Sheet's lip-sync
mode, the editor's lip-sync area, the mapping form, the template chooser) get their own note before C8.2b. Line numbers
are of `spec/07_sound_lipsync.md`. Open: Q1 (the model and its size), Q2 (the manifest's key), Q5 (hand-made tracks).

## 1. What the spec asks

| Requirement | Where |
|---|---|
| Eight shapes A-G, X in canonical order; reference artwork large and small, our own | 507-527 |
| Track model: `mouth[f]`, `manual[f]`, `label[f]`, `source`, `stale`; `showMouthShapes` per sound element | 529-542; 10 §4.14 |
| Detection a background job: progress (which placement of how many), cancel leaves the old track, offline, one undo step | 544-558 |
| Input: the placement's trimmed, loop-expanded audio mixed to mono | 562 |
| Recognition offline, deterministic, ≥ 5× real time, graceful acoustic fallback (loudness → B/C/D, low F2 → E/F, frication → G/B) | 565-572 |
| Editable phoneme map; default in ARPAbet; IPA accepted where the caller supplies phonemes | 573-587 |
| Silence: energy below an adaptive threshold (32 dB under the utterance peak) for ≥ 60 ms is X | 588-589 |
| Smoothing: minimum hold 2 frames at ≥ 24 fps, 1 at ≤ 12 fps, merge to the most similar neighbour (A↔G, C↔D, E↔F, B↔C); closed lips never dropped; anticipation N frames | 590-594 |
| Quantisation: largest overlap, ties to the segment active at the frame's start, empty → X | 595-597 |
| Store with `manual` false unless the caller keeps manual frames | 598 |
| Targets: ≥ 80 % agreement with a hand-made track (clean English, 24 fps); every silence > 150 ms is X; closed lips for ≥ 95 % of m/b/p; transcript-assisted ≥ 90 % | 600-602 |
| Options: min hold, anticipation, silence dB, language, phoneme map; per call with project defaults | 604-605; `lipsync.settings.*` |
| Transcript: dictionary plus letter-to-sound rules, forced alignment, weak parts fall back with `lipsync.alignmentWeak`; timed phonemes skip recognition (`lipsync.unknownPhoneme` → B); untimed phonemes aligned | 607-618 |
| Mapping rules (stored, name, property, order), apply with three policies, unmapped options, dry run, one step, auto re-apply opt-in | 640-681 |
| `manualEdits` confirmation as a parameter (`needs_confirmation {reason: "lipsync.manualEditsExist", manualFrameCount}`) | 859-862 |
| Six fresh mouth templates, drawings named and tagged `A`-`G`, `X` | 692-704 |
| D6: offline phoneme recogniser plus the map, forced alignment with a transcript; English pronunciation data at minimum | 1029 |
| User decision 4 (plan §6): the model downloaded on first use as a job with the `network` scope, signed manifest, SHA-256, per-user models folder; only the ONNX Runtime library bundled | plan §6 |

## 2. The pipeline

```
placement audio (C8.1a mixer, the placement alone, mono, 16 kHz)  ──►  recognition  ──►  segments (start, end, phoneme)
                                                                                         │
transcript ─► G2P ─► phonemes ─┐                                                         ▼
untimed phonemes ──────────────┴─► forced alignment ──────────────────────────────►  phoneme map ─► silence override
timed phonemes ──────────────────────────────────────────────────────────────────►  (07 §10.5 steps 2-6)
                                                                    ─► smoothing ─► quantisation ─► track (stored)
```

- **Audio.** The placement rendered alone through C8.1a's renderer (trim, loops, envelope and volume: what plays) in
  placement time, summed to mono, resampled to 16 kHz by the same deterministic filter.
- **Frames of analysis.** 25 ms windows (Hann), 10 ms hop, our own radix-2 FFT of 512 points, f64 throughout, no `std`
  transcendental in any value that reaches a result (cosine tables built by `tt_audio::num`).

## 3. Recognition engines (one trait, `Recogniser`)

### 3.1 The acoustic engine (always present; no model, no network)

Per hop: energy (dB under the utterance's peak hop), band energies 250-1000 (F1 region), 1000-2800 (F2 region),
2800-4000, 4000-8000 Hz; a voicing measure (normalised autocorrelation peak in 2.5-12.5 ms); the band ratios. Scores for
eight classes, then a Viterbi pass with a switching penalty:

| Class | Cue (07 line 570, with the closure cue for A) |
|---|---|
| X | energy below the silence threshold |
| A | a voiced dip ≥ 12 dB under both neighbours lasting 30-150 ms with low-frequency murmur (lips closed on m/b/p) |
| G | weak, diffuse high-band energy, unvoiced or weakly voiced (f, v) |
| B | strong 4-8 kHz energy (s, z, sh) or low openness with a front F2 ("ee") |
| C | voiced, mid openness (F1 band share mid), F2 front or central |
| D | voiced, high openness (F1 share high) and loud (within 6 dB of the peak) |
| E | voiced, mid openness, low F2 share (rounded) |
| F | voiced, low openness, low F2 share (oo, w) |

The engine's output is segments with a mouth class directly (no phoneme), and per-hop class scores that §4 uses to
align a transcript without the model. Its thresholds are constants in one table, tuned on the synthetic corpus only
(§7), never on the evaluation clips.

### 3.2 The model engine (when the model is installed and the runtime is present)

- ONNX Runtime loaded dynamically at run time (`ort` with `load-dynamic`) from next to the executable (the app bundle,
  the headless distribution) or a dev-only override; absent → the engine is unavailable and the acoustic engine runs,
  with the warning `lipsync.modelUnavailable` (SI-289). One thread, CPU provider, graph optimisation fixed, so a run
  repeats on one machine.
- A CTC phoneme recogniser (the model of Q1): 16 kHz input, frame posteriors over its phoneme alphabet (IPA for the plan's
  candidate) plus blank. Plain recognition: best path, merged runs, blank-separated, each phoneme's time from its
  frames. IPA symbols map to ARPAbet by one table (`phonemes.rs`); a symbol the table lacks is B with
  `lipsync.unknownPhoneme`.
- Inference past 30 s of audio runs in 20 s windows with 1 s overlaps, cut in the overlap's middle, so memory is bounded.

## 4. Transcript and phoneme alignment

- **G2P.** Words from the transcript (letters, apostrophes, digits read as words by a small table); each looked up in
  the pronunciation dictionary (CMU Pronouncing Dictionary, BSD-2-Clause, about 3.6 MB text, shipped compressed in
  `content/lipsync/`); stress kept, so `AH0` maps to C and `AH1`/`AH2` to D (07 line 580-581). Unknown words: our own
  letter-to-sound rules (about 300 context rules for English, written for this project). `language` other than `auto`
  or `en` answers the warning `lipsync.languageUnsupported` (SI-289) and uses the rules.
- **Alignment.** Left-to-right Viterbi over hops: states are the phonemes in order with optional pauses between words;
  minimum duration 3 hops (30 ms), self-loops; emission: the model's CTC log posteriors (CTC alignment with blanks)
  when the model runs, else the acoustic engine's class scores of the phoneme's mouth class. Confidence per word: mean
  log-likelihood margin over the best competing class; words under the threshold, and runs of them, are re-detected
  by plain recognition and reported as `lipsync.alignmentWeak` with their time ranges (07 line 612-614).
- **Timed phonemes** (`timeBase` placement or source; source times are mapped through the placement's in-point and loops)
  skip both. Untimed phonemes align like a transcript's.
- **Bounds:** transcript ≤ 100,000 characters, phonemes ≤ 100,000, audio ≤ the C8.1 hard bound; past them
  `sound.outOfRange`-style refusals of the lip-sync namespace: `arg.invalid` with `details.bound` (SI-282).

## 5. Map, silence, smoothing, quantisation (07 §10.5 steps 2-6)

All own f64 code, identical on both systems:

- Map: the editable phoneme map (project settings, `lipsync.settings.*`), ARPAbet keys, stress digits ignored except
  for `AH`; an IPA-keyed map is converted by the same table.
- Silence: hop energy < peak − `silenceThresholdDb` for ≥ 60 ms → X, whatever was recognised.
- Smoothing: segments shorter than the minimum hold (frames → seconds at the scene rate) merge into the neighbour of the
  most similar shape (pairs A↔G, C↔D, E↔F, B↔C; otherwise the longer neighbour); an A shorter than a frame is kept and
  forces A on the frame it touches most; anticipation shifts every segment earlier by N frames (clamped at 0).
- Quantisation: frame `f` of the placement spans `[(f − s)/fps, (f − s + 1)/fps)` in placement time; largest overlap
  wins, ties to the segment covering the frame's start; no segment → X.
- Store: one `mouths` string per placement with `producedFor` the placement's timing and the frame rate; `manual` empty,
  or with `manualEdits: "keep"` the old manual frames written over the new track.

## 6. The model's download and verification (user decision 4)

- **No command in spec A downloads a model.** Interim (SI-289): the download is the first phase of a `lipsync.detect`
  job, run only when the caller holds the `network` scope and the per-user setting `lipsync.model.allowDownload` is on
  (off by default; a person turns it on in the window's first-use question, a D-44 flow: *Download (about N MB)* /
  *Use basic detection*, default *Use basic detection*). Without them the job detects with the acoustic engine and warns
  `lipsync.modelUnavailable`. Rows proposed for spec A: `lipsync.model.get` (query) and `lipsync.model.download` (job).
- **Manifest.** `https://github.com/<repository>/releases/download/lipsync-model-<v>/manifest.json` and
  `manifest.json.sig` (Ed25519 over the manifest's bytes). The public key is a constant in `tt-lipsync`. The manifest
  names the model id and version, file name, size, SHA-256, licence and source, input rate, alphabet, and the ONNX
  Runtime versions it was checked with.
- **Job.** Fetch manifest and signature (≤ 64 KB each), verify; fetch the model to `models/.partial-<id>` with progress
  and Cancel (checked every 64 KB), stopping at the manifest's size (a longer body is refused); SHA-256; rename into
  `models/<id>-<version>.onnx` atomically; a sidecar record `models/<id>-<version>.json` (the manifest entry). Redirects
  ≤ 5, HTTPS only, timeouts on connect and idle. A file present at start is verified by size and SHA-256 once per
  session before use.
- **Folder:** `%APPDATA%\Toontown\models` / `~/Library/Application Support/Toontown/models` (the persist crate's per-user
  data directory).
- **No CI test reaches the network.** A local fixture server (`127.0.0.1`, plain HTTP allowed only under `test-hooks`)
  serves fixture manifests signed with a test key that only test builds accept, and a fixture model of a few KB built by
  test code. Hostile cases: bad signature, manifest of another key, wrong hash, truncated body, body past its size,
  redirect loop, a server that stalls (Cancel acknowledged within 100 ms), a full disk (a write error), a model that
  does not load.
- **Waits for the sign-in:** the real manifest and model as release assets, and the key (Q2).

## 7. The accuracy corpus (plan §7; Q5)

- **Synthetic** (in CI on both systems): utterances made by a small formant synthesiser in test code from phoneme
  strings with exact timings, at 24 and 30 fps, with silences of 100-400 ms, m/b/p in several contexts, noise added at
  three levels. Measures every rule exactly: silences over 150 ms are X, A for ≥ 95 % of m/b/p, frame agreement with
  the exact reference (reported; the 80 % target is for real speech).
- **Real speech:** 20 public-domain clips (LJ Speech), each with its transcript; their hand-made tracks come from a
  person (Q5). The suite reports agreement of plain and transcript-assisted detection for both engines once the tracks
  exist; until then it reports that the real-speech targets are not measured.

## 8. Determinism

The acoustic engine, alignment, map, smoothing and quantisation give identical tracks on both systems (CI compares
committed track hashes). The model's inference may differ between CPUs: the stated tolerance is **identical tracks on
one machine across runs and restarts, ≥ 99 % frame agreement between Windows and macOS** on the corpus; the stored
track is what counts.

## 9. Budgets

≥ 5× faster than real time (07 line 569) for each engine, release build, pinned to P- and E-cores, the worse compared;
60 s of speech; cold (model load included) and warm.

## 10. Mouth artwork and templates

- Eight reference shapes, large (256 px) and small (32 px), drawn by us as vector drawings and rendered by the final
  renderer into `content/mouths/` at build time by a committed script, so they are our own work.
- Six templates authored fresh by a committed script that drives the drawing commands (strokes, shapes, paint): adult,
  child, simple cartoon, animal muzzle, exaggerated comic, and one with teeth and tongue; each a drawing element with a
  peg, drawings named `A`-`G`, `X`, each tagged with its mouth shape. Stored as interchange bundles in
  `content/mouth-templates/`; listed by `lipsync.template.list` under `builtin:mouth/<name>` until the Library (M9)
  holds them (SI-284); imported by `lipsync.template.import` through the interchange path `doc.import.json` uses.

## 11. E3

`crates/executor/tests/c82_e3.rs` and `scripts/e3-lipsync.py`: a WAV of synthetic speech and its transcript → import →
`lipsync.detect` with the transcript (job) → a shape for every frame → `lipsync.template.import` → `lipsync.apply
{overwrite: "replace"}` → `describe_frame` at sampled frames names the drawing that matches the track at each.
