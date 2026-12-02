# M6 merge note: Staging and animation complete (in progress)

Branch `m6-staging-animation` off `main` at `d602880b` (the M5 merge `3a1f4355`, tag `m5`). Builder: Claude Opus 5.5.
Plans: `reviews/M6-C6.1-plan.md` (rulings from F-1 in its §19). This note is kept current from the start; it is
completed at the merge.

## 1. Checkpoints and closures

| Checkpoint | Scope | Closure |
|---|---|---|
| C6.1a | kernel: the 30 C6.1 commands, the Top / Side mapping, the scene answer form 1.3, the new tools in the gesture kernel | in progress |
| C6.1b | window: the Top / Side views, the Animation tools palette and menu, the scene views' context, display options, the Properties transform fields | not started |
| C6.2a / C6.2b | motion paths, keyframes, function editor, velocity, easing, cameras UI, motion recording | not started |
| C6.3a / C6.3b | bones, skinning, IK, skeleton properties; E4 interactive | not started |

## 2. What M6 delivered

(at the merge)

## 3. The deferred list by owner (D-31)

At the start: 13 entries owned by M6 (1 by C6.1, 12 by C6.2), 18 by later milestones (M5 merge note §3).

## 4. The spec issues M6 raised (SI-225 onward)

| SI | Interim decision | Question for the user |
|---|---|---|
| SI-225 | the Properties transform fields edit static values (05 §8) | keyed (04 §6.1) or static (05 §8)? |
| SI-226 | two display options in their 01 keys, six in the settings store, `effects` from `fx` | add six keys to 01 §7.3? |
| SI-227 | the Top / Side scale, scene points and depth readings | confirm the readings |
| SI-228 | one slot state for Switch Active View | one command? |
| SI-229 | the per-node path display in `session.json` | a spec A read-back member? |
| SI-230 | one hierarchy operation for both families | equivalents, or retire one? |
| SI-231 | snap last keyframe behaves as 05 §6.5 | correct 01's description? |
| SI-232 | ruled F-15: one state in the 01 §7.3 keys; "always visible" default kept off (c43a_r1_review case 6 pins it; sent) | open for the user; the default awaits the orchestrator |
| SI-233 | `keepWorld` corrects the static values only | what do key offsets add? |
| SI-234 | withdrawn: the scene had its camera; empty drawings have no segment (F-17 investigation) | none |

## 6. Tests that failed on a run later made green, and what was done (the M11 list)

| Test (owner) | Runs | Done |
|---|---|---|
| the reviewer's `tests/adversarial/c43b-r2s-static.py` (parity counts: `total == action + read + agent + deferred`) on both `check` jobs; `lint` and `desktop diagnostics` clippy (`-D warnings`: a function not yet used) | 46786294097 (on `f12d288b`, cancelled once superseded) | **defects of that intermediate commit, not margins:** the parity manifest (`desktop/src/ui-bindings/parity.json`) was regenerated only in `e97588cd` (the worktree had no `node_modules` until then), and `anim_display::peg_only` was used only from `e97588cd`. Locally on the later head: 86/86 reviewer Python suites, clippy clean. No reviewer file touched |

## 8. Known limits

(at the merge; M5's §8 limits stand: the commit cost on heavy scenes, keying cost as keys accumulate)

## 9. Checks only a person can make

(`reviews/manual/M6/`, at each window handoff)
