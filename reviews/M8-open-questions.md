# M8 open questions

Each question is committed as soon as it is written. "Not a stop" means work goes on with the interim named.
Rulings answer with H-numbers (ledger: `reviews/M8-C8.1-plan.md` §13).

| # | Part | Question | Interim (not a stop) | Status |
|---|---|---|---|---|
| Q1 | C8.2a | The lip-sync model's size: `wav2vec2-lv-60-espeak-cv-ft` (Apache-2.0) is about 1.26 GB f32 / about 320 MB int8, not the plan's 80 MB. Accept it at about 320 MB int8, choose a smaller permissively licensed phoneme model (candidates to be listed with licence and size), or ship the acoustic engine only with the model mechanism in place? | mechanism built and tested against a fixture model; the acoustic fallback is the engine | open |
| Q2 | C8.2a | Who generates and holds the Ed25519 private key that signs the model manifest? Proposal: you, with a committed script, kept out of the repository; the public key built into the application | a test key for the fixture server only | open |
| Q3 | C8.3a (and AAC in C8.1a) | Codec posture for imports (M0 escalation list item 3): FFmpeg's native LGPL decoders, platform-accelerated decoding only, or a narrower list? Includes AAC decoding of `.m4a` (07 §2.1 MUST) | the pure-Rust AAC-LC decoder enabled in C8.1a; the sidecar's decoder whitelist waits | open |
| Q4 | C8.3a | May I install MSYS2 and NASM into one folder outside the repository (`C:\Users\<user>\work\tt-sidecar-build\msys64`), removed when the build is recorded, to build the Windows sidecar locally? | otherwise the Windows build waits for CI with the macOS one | open |
| Q5 | C8.2a | 07's 80 % / 90 % lip-sync targets compare with a hand-made track, which I cannot make (I cannot listen). A person follows `reviews/manual/M8/C8.2-reference-tracks.md` (about 2 hours) on 20 public-domain clips? | synthetic corpus with exact truth; the real-speech figure reported as not yet measured | open |
