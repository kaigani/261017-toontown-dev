# M6 C6.2a design note 5: the typed channel edit (ruling F-29; F-32's targets)

Status: design; §1 measured; F-52 ruled on §6's question (§3.1). C6.2a starts with it (F-35). Plan: `reviews/M6-C6.2-plan.md` §4.

## 1. What a key add costs now, and where (measured before any change)

The plan's scene (`TT_BUDGETS_SCENE`, 1,000 elements, 200 pegs of 75 to 100 keys a channel), release, pinned to the
performance cores and to the efficiency cores (F-39), `c61p_measurements::key_add_on_two_hundred_pegs` with the
handler's phases timed: for each node,

1. `data_of`: the node's evaluation data (`NodeData::read`: every channel parsed into curves, the path built);
2. `ChannelEdit::read`: the element's whole entry serialised to JSON (`entry_raw_json`), its channels cloned twice
   (`channels`, `original`);
3. `put_key` for each pose channel: the channel's key list cloned, a linear search for the frame, an insert, the list
   written back whole (`set_keys`);
4. `stage`: one `add /channels/<name>` operation per changed channel, carrying the whole channel;
5. the model's patch (`Document::with_patched_entries_undo_only` → `staged_commit`): the entry's JSON patched,
   re-parsed and validated as a whole, diffed against the old entry for the change records and the undo patch
   (`keyed_array_diff`: one operation per key, M1 C1.2), the index shard replaced;

and the commit path after the handler (C6.1p's, measured then at about 31 ms on this scene).

Measured on `4f39fbd1` (2026-12-03), two instrumented release builds (the handler's phases; then the run's own
phases, F-38's timers), the instrumentation never committed; five calls each, ranges over the five, ms:

| Phase | Keyed (200 pegs × 75-100 keys), P cores | Keyed, E cores | Unkeyed (200 new pegs), P cores | Unkeyed, E cores |
|---|---|---|---|---|
| the whole command (p50 / p95, the test's own timer, first build) | 7,216 / 7,416 | 11,866 / 12,201 | 129 / 284 | 215 / 502 |
| 1. `data_of` | 39-53 | 58-87 | 15-16 | 25-30 |
| 2. `ChannelEdit::read` | 671-795 | 993-1,334 | 0.9 | 1.4-1.7 |
| 3. the key edits (`put_key` …) | 382-410 | 644-701 | 6.2-6.5 | 10.4-10.9 |
| 4. `stage` (the whole-channel operations) | 154-185 | 239-319 | 2.1-2.3 | 3.5-3.8 |
| 5. the model's patch (`Changes::stage` → `staged_commit`) | 2,959-4,115 | 5,077-5,877 | 49-57 | 90-101 |
| `anim.changed` | 58 | 106-110 | 0.8-0.9 | 1.2-1.6 |
| after the handler: `finish` (the commit: change records, revisions) | 1,706-2,051 | 2,766-3,301 | 23-29 | 38-42 |
| after the handler: `accept` (the history and the revision log) | 208-353 | 364-632 | 15-160 | 27-349 |

**What it shows.** Of 7.2 s (performance cores), 3.0 to 4.1 s are the model re-patching, re-parsing, re-validating and
diffing the 200 whole elements (phase 5); 1.7 to 2.1 s are the commit's `finish` after the handler, which works on the
same whole entries again; 0.7 to 0.8 s serialise them (phase 2); 0.4 s the key edits that clone each key list. All of it
grows with the keys present, not with the keys added. The bound (500 ms, 1.5 times the unkeyed 129 to 284 ms) needs
phases 2 to 5 **and** `finish` to work on the touched keys only: §3 items 1 to 3 cover phases 2 to 5; `finish` is
outside the handler, so §6 applies (below).

## 2. What must not change

The semantics, refusals, results, change records, undo and redo, `anim.changed`'s frames (`ChannelEdit::affected`),
and the document bytes: the existing suites run unchanged as the oracle (M3's `c32_*`, `c61_*`, `c52a_*`, the
Timeline's key operations, the reviewer suites that pin `anim.key.*`), plus §4's differential test.

## 3. The change

1. **A typed read.** `ChannelEdit` reads the element's channels from the typed document (`Element`'s channel values),
   not from its serialised entry; only the channels an edit names are converted, and `original` keeps what `affected`
   needs (the key frames of the changed channels), not a second copy of every channel.
2. **Edits that touch only what they change.** A key added or replaced is found by binary search on its frame (the key
   lists are ordered, `Check`); the edit records an operation at its array position (`add
   /channels/<name>/keys/<i>`, `replace /channels/<name>/keys/<i>/value`), and the neighbours' handles and velocity pins
   only where the spec changes them. A channel created or removed stays one `add` / `remove` of the channel.
3. **A model fast path for those patches**, as `appended_strokes` is for a stroke append (C42B-R1-04): one element entry
   whose operations only add or replace keys of existing channels (and add or remove whole channels). The new keys pass
   the object input path on their own (`from_json`: schema, normalisation, checks); the typed element is edited in
   place and checked as a whole (`Check`: ordered unique frames, finite values, unique ids); the undo patch is the
   general path's for the same operations (a key add's undo is one `remove`, its redo the verified patch the first undo
   returns, as now). Any other shape, or anything refused, falls back to the general path, which reports exactly.
   **Debug builds run both paths and require the same document and commits** (as the append path does), so every test
   that adds a key checks the fast path against the general one.
4. **Who moves to it** (the plan's list): `anim.key.add`, `.remove`, `.move`; `anim.transform.set` with `target:
   "key"`; keyed flips; reset; stretch; loop; `anim.path.*`; `anim.function.*`; `anim.camera.set` (dynamic field of
   view); the Timeline's key copy, paste and drag; and from C6.2 recording and `anim.channel.*`. Each call site keeps
   its logic; only `ChannelEdit`'s read, its key operations and its `stage` change.

### 3.1 Ruled (F-52) and the order of the steps

F-52 allows `finish` to change under conditions: the typed edit and the model's fast path cross-checked against the
general path in every debug test (documents and change records byte for byte), as the stroke-append fast path is;
`finish` may take the fast path's change records with the commit oracle left on for it; the suites that pin change
records, revisions, `doc.diff` and the history run unchanged (a builder test that needs a change goes to the
orchestrator first). The steps, each measured pinned both ways before the next:

1. **The model's fast path** (`Document::keyed_element_ops`, beside `appended_strokes`): element entries whose
   operations are only `add`, `remove` or `replace` of whole keys at `/channels/<name>/keys/<i>`, or `add` / `remove`
   of a whole channel. The element is cloned typed; each new or replacing key passes the object input path on its own
   (`from_json`), keys are inserted or removed at their positions, the element is checked whole (`Check`), and the
   derived data rebuilt as the general path does. The undo is built as the general path's `verified_diff` builds it
   for these shapes (per channel in the entry's map order: one `remove` per added key in descending index carrying the
   committed key's canonical JSON, the kept keys' field `replace`s in ascending position, one `add` per removed key),
   and **debug builds run the general path too and require the same document and the same commits**.
2. **`ChannelEdit::stage` emits those operations** for a channel that existed and still exists (keys compared by id
   with the channel as read): removes in descending original index, adds in ascending final index, whole-key replaces
   at the final index; a created or removed channel stays one operation. Shapes the fast path does not take go to the
   general path unchanged.
3. **A typed, lazy read.** `ChannelEdit` converts a channel to JSON only when a call site asks for it (most commands
   touch a few channels), not the whole entry.
4. **`finish` takes the fast path's change records** (the objects the operations created, removed and modified, built
   from the typed values) for a commit made only through the fast path; the commit oracle (the structural
   `change::diff` of the two documents) stays on in debug builds and must agree byte for byte.

## 4. The oracle (not optional)

- **Differential:** a property test (`proptest`, 64 cases in `check`, 256 in `review properties`) builds random
  channel sets (keys at random frames, every interpolation, velocity pins, a motion path) and applies random key
  operations through the old edit (kept behind a test-only switch until the step's review closes) and the new one:
  byte-identical documents, change records, undo patches and `anim.changed` payloads.
- **The fast path against the general path** in every debug test (§3 item 3).
- **The existing suites unchanged**, the reviewer suites included (search rule, F-36 widened).

## 5. Targets (F-32)

`anim.key.add` on the 200 pegs of 75 to 100 keys: p95 at most 500 ms and at most 1.5 times the same command on 200 new
pegs without keys, release, the plan's scene, pinned both ways, the worse compared; the same two bounds for
`anim.key.remove` and `anim.key.move`; the 1,000-key `anim.function.key.set` sequence measured and reported. CI shape:
the keyed / unkeyed ratio at a tenth of the scene at most 2.

## 6. What would stop me, and what §1 found

If §1 showed the cost outside the handler's own work (the commit path, the index), the change of §3 alone would not be
the step and the breakdown would go to the orchestrator before code. It does, in part: `finish` (1.7 to 2.1 s on the
performance cores) works on the whole touched entries after the handler. Proposed, for a ruling before code: the model's
fast path (§3 item 3) also returns the change records of its operations, and `finish` takes them from the commit
instead of diffing the entries again (C6.1p's commit path, `reviews/M6-design-commit-path.md`, changed only there:
the general path keeps its diff). The bound is not reachable with the handler's phases alone (`finish` alone is above
it).

## 7. As built so far (measured after each step, pinned both ways)

`anim.key.add` on the plan's 200 pegs of 75 to 100 keys, release, `c61p_measurements::key_add_on_two_hundred_pegs`
(p50 / p95 ms; receipts `reviews/evidence/M6-C6.2a/f29-*`):

| Step | Performance cores | Efficiency cores | Unkeyed, P / E (p50) |
|---|---|---|---|
| Before (§1) | 7,216 / 7,416 | 11,866 / 12,201 | 129 / 215 |
| 1, 2: the model's key fast path; key operations staged | 5,721 / 5,956 | 9,691 / 9,905 | 92 / 166 |
| 3a: the fast path's undo from the keys that differ | 5,820 / 5,932 | 9,722 / 9,873 | 96 / 162 |
| the fast path taking a whole channel put in place (a motion path staged whole; it had declined every call) | 4,157 / 4,490 | 6,919 / 7,308 | 88 / 158 |
| 4: the keyed-elements diff (the changed channels' objects) | 3,956 / 4,027 | 6,828 / 7,176 | 89 / 155 |
| 4: the records from the keys that differ and the channel's own view | 2,873 / 3,021 | 4,929 / 4,978 | 91 / 158 |
| 3: `ChannelEdit` typed (no element serialised on read; typed key puts; only added or changed keys serialised) | 1,616 / 1,660 | 2,944 / 2,995 | 81 / 145 |
| 4 completed: the channel's record from its key ids (no stub lists built); typed key checks | 1,161 / 1,209 | 2,032 / 2,110 | 84 / 148 |
| the fast path checks only the touched channels | 1,180 / 1,219 | 2,049 / 2,260 | 88 / 146 |
| F-58: the revision log weighs the replaced elements by the typed estimate (§7.1) | 992 / 1,077 | 1,816 / 1,996 | 85 / 149 |

**Where the remaining 1.2 s goes** (performance cores, one call, instrumented): the model's fast path 360 to 410 ms
(the touched channels' checks 120, the derived data's rebuild 95 to 115, the element's typed clone and the new keys'
input path the rest); the revision log's weight in `accept` 183 ms (`heap::entry` serialises each replaced element to
estimate it; its numbers are the memory budget's, pinned by `c52a_history_size` and the reviewer's `c61p_r2_memory`);
`finish` 260 to 270 ms (the change records 135, stamping 80); the key edits 85 to 95 ms; staging 55 ms; the evaluation
data 30 ms.

**Oracles in force:** every debug test runs the general patch path beside the key fast path (documents and commits
byte for byte) and the general diff beside the keyed-elements diff (the change records: kind, key, type, parent, index
and patch). 61 animation test binaries (346 tests) and `tt-model` pass with both on. Since F-58 both oracles take the
commit oracle's form (F-21): on in test builds and under the `commit-oracle` feature in release, a difference refusing
the commit with `internal` (no longer a debug panic), so the differential test (§7.4) runs them in release too.

### 7.1 The typed estimate (ruling F-58)

`crate::heap::entry` weighs an entry as the document keeps it, typed, in its own `Arc`, without serialising it: the value
is walked through its `Serialize` implementation by a serializer that builds nothing (`heap::Walk`). The walk sees each
container with its elements: a string at its length, a vector at its elements' inline size (a quarter more for the room
growth leaves), a `BTreeMap` as its nodes of eleven slots, an `IndexMap` or a JSON object as entries and an index table.
The standard containers pass their elements by reference, so an element's inline size is taken from what the walk sees
(each derived field at its exact `size_of_val`, a number at its width, a header for a string, vector or map, a skipped
field at 40 bytes). Three things the serialised form hides are taken from the declared type: an object ID (`Id` is an
`Arc<str>`: its text is shared by every version of the entry, so a version holds its pointer alone, which is what the
bounds count, a version beside the others); an insertion-ordered map against a B-tree; a zero-sized type tag (no heap).
A colour and a time stamp serialise as text and are held as numbers (`collect_str`: inline, no heap).

- **Every entry kind** has the typed estimate (project, library, palette, bank, drawing, scene, element); none keeps the
  JSON one. `ChildList` and `ChildRef` (a list of child IDs serialised as stubs) now serialise their stubs straight from
  the IDs (`StubOut`: the same JSON, the golden suites unchanged), so the walk sees the IDs they hold and serialising a
  project, a bank or a scene allocates no stub objects.
- **Where it applies:** the revision log's weight (`session::snapshot_weight`, whose 3/5 factor on the JSON estimate is
  gone) and the undo history's snapshot steps (`history::edit_size`): the two bounds count the same estimate. The JSON
  estimate stays as `heap::entry_json`, behind `test-hooks`, for the record.
- **Against the counting allocator** (`tests/c62a_typed_estimate.rs`; each entry held alone beside another version of
  it, parsed by the input path and cloned as revision stamping commits it; held over typed, then typed over JSON):

| Fixture (the memory tests') | Kind | Held / typed, parsed | Held / typed, cloned | Typed / JSON |
|---|---|---|---|---|
| the sample, every entry kind | bank, drawing, element, library, palette, project, scene | 0.77 to 1.03 | 0.73 to 1.03 | 0.11 to 0.32 |
| `c52a_history_size`'s crowded drawing (1,000 and 2,000 strokes) | drawing | 0.98 | 0.98 | 0.16 |
| `c61p_r1_memory`'s 5,000-character note | element | 1.00 | 1.00 | 0.52 |
| `c61p_r2_memory`'s and `c61p_index_weight`'s 5,000 channel-less pegs | element | 1.00 | 1.00 | 0.12 |
| the plan's scene, 200 pegs of 75 to 100 keys (release) | element | 0.99 | 0.99 | 0.09 |
| the plan's scene: the revision log after 8 key adds (`log_counted` against `log_take`) | log | 1.34 | | |

  The JSON estimate held 0.09 to 0.52 of what it counted per entry; on the keyed pegs it counted 362 MB for one commit's
  200 elements (32 MB held), more than the log's 256 MB budget alone.
- **The seven memory tests** run unchanged and pass (16 tests). Their printed ratios, the JSON estimate first: history of
  small notes 1.05 / 1.06, of long notes 1.01 / 1.01, of strokes 0.99 / 0.99; the revision log on 2,000 strokes 0.71 /
  1.17; the log of 20,000 pegs 0.99 / 0.99; 400 replacements 1.02 / 1.04 (the history 1.01 / 1.01); the log of 5,000
  pegs 0.99 / 0.99 and its snapshot history 0.99 / 1.00. One printed line is not a ratio the test asserts:
  `c52a_history_size`'s snapshot step (the process's memory after a restore and 260 changes, the revision log
  included) holds 42,598 B more than without the restore, of which the history counts 20,257 B (the JSON estimate:
  48,300 of 41,601); the JSON estimate's five-fold count of Bob's element covered that remainder before.
- **Cost:** the log weight of a key add on the 200 keyed pegs falls from 183 ms to 10 to 12 ms (performance cores).

### 7.2 Remove, move and the 1,000-key sequence (F-32, measured after F-58)

Release, the plan's scene, pinned (receipts `reviews/evidence/M6-C6.2a/f58-*`); p50 / p95 ms, unkeyed in brackets:

| Measurement | Performance cores | Efficiency cores | Bounds (500 ms; 1.5 × unkeyed) |
|---|---|---|---|
| `anim.key.add`, 200 pegs | 992 / 1,077 (85 / 99) | 1,816 / 1,996 (149 / 153) | both missed |
| `anim.key.remove`, 200 pegs (the frame keyed first, not timed) | 1,315 / 1,360 (58 / 146) | 2,383 / 2,473 (100 / 238) | both missed |
| `anim.key.move`, one node a call, 200 calls | 13.0 / 13.9 (6.3 / 6.7) | 22.8 / 25.5 (11.0 / 11.7) | 500 ms met; 1.5 × missed (2.2 ×) |
| the 1,000-key `anim.function.key.set` sequence, per call | 15.4 / 16.6; 15.6 s in all | 27.7 / 30.1; 28.0 s in all | reported |

The causes are the add's (§7.3): the per-element work after the edit grows with the element's keys, not with the keys
touched. The move's absolute time is small; its ratio is the same per-element cost on one node.

### 7.3 Where the remaining time goes, and what 500 ms would take (for the orchestrator's ruling)

One keyed `anim.key.add` on the performance cores, instrumented (F-38's timers and the handler's phases), ms:

| Phase | ms |
|---|---|
| the handler | 585 to 744 |
| · the model's fast path (the touched channels' checks about 120, the derived rebuild 95 to 115, the element's typed clone and the new keys' input path the rest) | 357 to 448 |
| · the key edits | 83 to 121 |
| · staging | 50 to 57 |
| · the evaluation data, the read | 30 to 41, 7 to 11 |
| `finish` (the change records about 135, revision stamping about 80) | 245 to 284 |
| `accept`: the log weight 10 to 12, the record 12, the budget pass freeing dropped snapshots 0 to 97 | 30 to 126 |

The efficiency cores take about 1.83 times as long, so 500 ms there is about 273 ms on the performance cores: about
720 ms of the 1,000 would have to go. What would take it, largest first (estimates on the performance cores):

1. **Channels shared between an element's versions** (the model's `Element` holding `Arc<Channel>`, or each channel's
   keys in an `Arc`): the fast path's element clone, revision stamping's clone of every committed entry
   (`document/stamp.rs`) and the key edits' channel copies would copy only the touched channels: about 290 ms. A model
   change under every channel reader.
2. **Checks local to the keys changed** (order and uniqueness against the neighbours) instead of the whole touched
   channels: about 100 ms.
3. **An incremental index update for key operations** (the keys' index entries added and removed, not the element's
   shard rebuilt): about 80 ms.
4. **Change records without serialising each new key twice** (`own` and the patch): about 60 ms.
5. **Dropped snapshots freed off the document thread** (the budget pass): up to 97 ms, the memory released later.

Together about 630 ms: about 400 ms would remain on the performance cores, about 730 ms on the efficiency cores. The
performance cores' 500 ms is within reach of items 1 to 3; the efficiency cores' is not without more than these (the
per-node work of the handler: evaluation data, staging). Not started: F-58 asks for the ruling first.

**Found while measuring, outside F-32's three commands:** the undo of the 200-peg key add took about 3.4 s (traced
and fixed under F-59 item 3: §7.5). **F-59 accepts F-29's result as it stands** and records the bound as not met; the
five candidates go to M11 C11.1 with F-28 and F-37 (the merge note's §3 and §8).

### 7.4 The differential property test, as built (§4)

`tests/c62a_key_differential.rs`: random sequences of 2 to 11 key operations (`anim.key.add` on one or two nodes and
channel subsets, `anim.key.remove` of a frame or of every key, `anim.key.move`, `anim.function.key.set` with values,
handles and constant segments, `anim.function.curveType.set` of every curve type) on Bob (rotation, scale and velocity
keys with an easing, a motion path) and a new peg, at frames chosen so that keys meet. **One departure from §4:** the
old JSON edit was replaced in step 3, not kept behind a switch; the reference is the general path it fed. Each commit
is checked by the two oracles (the general patch path's document and commits, the general diff's change records); the
whole sequence undone gives both elements back byte for byte (revisions aside), and redone gives the final ones; every
node whose element changed has an `anim.changed` naming at least the channels whose content changed (the frame range
is the old edit's semantics and has no reference left to compare with). 64 cases in `check` (2.7 s), 256 in release
with `commit-oracle` in the properties job (12.5 s). About 40 per cent of the generated commands commit; the rest are
the commands' own refusals (no key at the frame, a channel the node cannot have). It fails when the keyed diff's record
index is off by one (debug and release) and when `anim.changed` leaves a channel out (mutation checks, reverted).

### 7.5 The undo and the redo of key edits (ruling F-59 item 3), and the shape test (item 2)

**The trace** (performance cores, the undo of the 200-peg add): `align::prepare` 1,330 ms, the model's patch 1,750 ms,
the change records 135 to 168 ms, stamping 67 to 95 ms. Two causes:

1. The replay's precondition check read the whole element as JSON and, since a key edit's undo inserts into or removes
   from arrays, applied each operation to a working copy of the whole entry before checking the next.
2. The key fast path declined every replay: an add stages a motion path whole, but its stored undo and redo are the
   path's point operations (`/channels/position/points/<i>`), and a key move's replay replaces one member
   (`/channels/<name>/keys/<i>/frame`); the fast path took whole keys and whole channels only.

**The fix, local to the two places:** the fast path takes whole motion points and an operation on one member of a key
or point (applied to that item's JSON, which passes the input path again; the oracle compares the result with the
general path's). The check takes, in order: the typed route (whole-item removes and replaces, member replaces and
whole-channel removes and replaces, each item serialised alone, positions mapped back through the patch's earlier
removals, an item addressed twice declined); else one working copy per channel; else the whole entry as before, which
also reports every refusal. Test builds and `commit-oracle` compare each success with the whole entry's check, a
difference refusing with `internal`.

Measured beside the commands (release, the plan's scene, pinned; p50 / p95 ms; receipts
`reviews/evidence/M6-C6.2a/f59-undo`):

| On the 200 keyed pegs | Performance cores: command / undo / redo | Efficiency cores: command / undo / redo |
|---|---|---|
| `anim.key.add` | 913 / 641 / 697 (p95 940 / 782 / 709) | 1,729 / 1,238 / 1,281 (p95 1,756 / 1,481 / 1,336) |
| `anim.key.remove` | 1,384 / 613 / 611 (p95 1,445 / 638 / 754) | 2,373 / 1,130 / 1,128 (p95 2,456 / 1,138 / 1,301) |
| `anim.key.move`, one peg a call | 13.1 / 7.9 / 7.9 (p95 14.0 / 8.3 / 8.4) | 22.9 / 13.9 / 13.8 (p95 24.5 / 14.6 / 14.5) |

Before the fix (performance cores, p50): the undo of the add 3,518 ms, its redo 2,257; the undo of the remove 2,164, its
redo 3,225; the move's undo and redo 17.7 and 17.6. On new pegs every undo and redo was and stays within a few
milliseconds of its command.

**The shape test** (`tests/c62a_key_shape.rs`, release, CI's properties job; D-45): at a tenth of the plan's scene (20
pegs of six spline channels of 75 to 100 keys, beside 20 new pegs), the keyed add over the new pegs' at most 36
(measured 21.4 to 22.8 on the performance cores, 21.6 to 22.1 on the efficiency cores, three runs each; receipts
`reviews/evidence/M6-C6.2a/f59-shape`), the undo of the keyed add over the add at most 1.35 (measured 0.94 to 0.96;
the check before the fix gives 1.71, which fails it), the keyed add at most 2,000 ms (measured 106 to 109 and 196 to
198 ms). **What the ratio does not see:** with the key fast path switched off, the new pegs' add (which creates its
channels through it) slows as much as the keyed one and the ratio falls to 16; a read of the same pegs as a reference
slowed too. So a debug test requires the path itself: the model counts the key fast path's commits in test builds, and
a keyed add, remove and move, and the undo and the redo of each, must each add one (it fails at the first step with the
fast path off).
