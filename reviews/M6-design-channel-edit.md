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

**Where the remaining 1.2 s goes** (performance cores, one call, instrumented): the model's fast path 360 to 410 ms
(the touched channels' checks 120, the derived data's rebuild 95 to 115, the element's typed clone and the new keys'
input path the rest); the revision log's weight in `accept` 183 ms (`heap::entry` serialises each replaced element to
estimate it; its numbers are the memory budget's, pinned by `c52a_history_size` and the reviewer's `c61p_r2_memory`);
`finish` 260 to 270 ms (the change records 135, stamping 80); the key edits 85 to 95 ms; staging 55 ms; the evaluation
data 30 ms.

**Oracles in force:** every debug test runs the general patch path beside the key fast path (documents and commits
byte for byte) and the general diff beside the keyed-elements diff (the change records: kind, key, type, parent, index
and patch). 61 animation test binaries (346 tests) and `tt-model` pass with both on.
