# M6 C6.1p design note: the commit path

Status: before code (ruling F-13: no code before this note is pushed; the questions of §8 go to the orchestrator, the
rulings come back, then the build). Builder: Claude Opus 5.5. C6.1p is M6's kernel part for the M11 C11.1 tickets of
rulings E-44 (every commit rebuilds the derived data and checks the whole document) and E-73 (the history and the
revision log's memory), pulled forward by F-13. Its own handoff (`reviews/M6-C6.1p-handoff.md`) and review; no GUI
hold.

## 1. The measured breakdown of one commit

Receipt: `reviews/evidence/M6-C6.1p/commit-phases-release.txt` and `commit-profile-release.json`, from
`crates/executor/examples/c61p_commit_profile.rs` on the plan's §6.2 scene (800 drawings, 200 pegs keyed over 9,999
frames, as `c61_budgets` keeps it), release build, 30 commits of each case, each undone, timed with temporary phase
timers (removed; the example times the whole call).

| Phase | Rename of a drawing element (mean, ms) | Keyed rotation of a peg (mean, ms) | Undo of either (mean, ms) |
|---|---|---|---|
| Whole call (p50 / p95) | 375 / 411 | 348 / 358 | about 350 |
| The handler stages the change: `Document::with_patched_entries_undo_only` | 120 | 114 | (in the undo's own path) |
| · parse and replace the touched entry | 0.3 | 5.2 | 2.5 |
| · **`rebuild_derived`** (element→scene and bank maps, the whole object index) | **117** | **103** | **109** |
| · **the integrity check** (`issues()`: every entry's object checks and the cross-entry rules) | 2.9 | 2.8 | 2.9 |
| · the verified undo diffs of the touched entry | under 0.5 | under 1 | — |
| `finish_staged`: change records (`changes_between`) | 1.2 | 4.4 | — |
| `finish_staged`: stamping the revisions (`with_revisions`) | 131 | 111 | 119 |
| · of which **`rebuild_derived` again** | **130** | **110** | **119** |
| **The revision log** (`log_commit`) | **60** | **60** | **61** |
| The undo record (`history.push`, its memory bound) | under 0.01 | under 0.01 | under 0.01 |
| The executor's own part (observe, rollback, events, settle) | about 1 | about 1 | about 1 |

**Reading.** About 66 per cent of every commit is `rebuild_derived`, done twice: once on the staged document and once
more after stamping the revisions, which changes only `rev` values. The revision log takes 16 per cent:
`snapshot_weight` walks every entry key and the object count, and the log's memory budget sums every kept record on
every commit. **The integrity check is not the problem (3 ms).** The undo record and the executor's own part are under
2 ms together. The handler's own work is under 1 ms for a rename and about 5 ms for a keyed rotation (the element's
channels parsed and re-validated).

## 2. What the derived data is

`rebuild_derived` (`crates/model/src/document/mod.rs`) recomputes, from the whole document:

- `element_scene` (element → scene), by every scene's tree order;
- `bank_users` (bank → elements using it) and `drawing_bank` (drawing → bank);
- `index` (`document/index.rs`): every addressable object (project, pens, assets, palettes and their styles and
  swatches, banks, drawings and every node and stroke, scenes, elements and every channel, key and point, the library)
  by its key, the container-local candidates, duplicates, and the objects whose revision is ahead of the document's.

All four are rebuilt on every commit although a commit touches one or a few entries: the index is the bulk (one
`Location` with two `String`s per object; tens of thousands of objects on the plan's scene).

## 3. The change proposed

1. **The index sharded by entry, shared between revisions.** `Index` keeps one shard per package entry
   (`BTreeMap<EntryKey, Arc<EntryIndex>>`, each shard the locations of its entry's objects), and the global lookups
   (`by_key`, `local`) as a fixed number of hash shards (256 `Arc<HashMap>` chosen by the key's hash). A commit
   rebuilds the shards of the entries it touched, removes those of deleted entries, and copies only the hash shards that
   the touched objects' keys fall in (copy-on-write through `Arc::make_mut`); untouched shards are shared with the
   previous revision. `duplicates` and `ahead` become counts kept per shard and summed on read. No new dependency.
2. **Stamping updates revisions in place.** `with_revisions` changes only `rev` values of the stamped keys: it updates
   those locations' `rev` in the shards it copies, and rebuilds nothing.
3. **The other maps per scene and per bank.** `element_scene` and `bank_users` are recomputed for the scenes and banks
   the commit touched (a structural change in a scene's tree, an element's bank), and `drawing_bank` for the touched
   banks; the others are shared (`Arc` per scene and per bank).
4. **The integrity check: what the commit touched, plus the cross-entry rules.** The object checks run on the touched
   entries only (the untouched ones are already validated, as the `validated` marks record today); the cross-entry
   rules run as now over the whole document (§4).
5. **The revision log's weight from the change.** `snapshot_weight` weighs the entries the transaction replaced (its
   change keys, not every entry key), with the index's share estimated from the touched shards; the log's memory total
   is kept as a running sum updated when a record is added, trimmed or released, instead of a sum over every record on
   every commit.
6. **The key-list diff by frame** (F-13 item 3; E-44's second and third tickets). A key added to a channel today makes
   the step's undo patch replace the channel's whole key array, so undo memory grows with the square of the keys and
   `anim.key.add` slows with the keys present. The verified diff (`verified_diff`) learns arrays of identified items: a
   channel's `keys` matched by `frame`, a path's `points` by `id`, giving one `add`, `remove` or `replace` per changed
   item (JSON pointer by index, as today's patches), and is verified as now (applied to the committed entry, the result
   compared with the canonical before). A diff that does not verify falls back to today's whole-array replace.

## 4. What stays whole-document, and why

- **The cross-entry integrity rules** (entry membership in the project's lists, every reference resolving, an element
  in one scene, the scene tree's shape): they are about relations, a touched entry can break a rule whose evidence is in
  an untouched one (a deleted element still listed by its scene, a palette still referenced), and they cost 3 ms on
  the plan's scene. They stay whole until a measurement shows them past the budget; then the touched entries' own
  references and the lists that name them are checked, which is the same rule set restricted by the change records.
- **The document's own clone** (`Document::clone` copies the maps of `Arc`s: about 2,000 pointers on the plan's
  scene, measured under 0.1 ms).
- **Load, repair and save** (`assemble`, `load_repair`, the package writer): they read every entry anyway.

## 5. The oracle (F-13 item 2; not optional)

- **In test builds** (`debug_assertions`, and a `commit-oracle` cargo feature for the release test jobs that want it),
  every commit also runs the whole-document derivation and check on its result (`Document::rebuild_derived_full`, the
  present code kept as the reference, and the full `issues()`), and compares: the index (every location, the local
  candidates, duplicates, `ahead`), the three maps, and the issue list. A difference refuses the commit with `internal`
  ("the incremental derivation differs from the full one", naming the first differing key), so every test that commits
  fails on it; product code keeps its no-panic rule. Release product builds skip the comparison.
- **A property test** (`proptest`, already a dev-dependency) drives random command sequences through the oracle on the
  fixture: element create, delete, rename and reparent; key add, remove, move and segment changes; path point edits;
  drawing strokes add, set and delete; scene creation where it exists; undo and redo at random depths; atomic batches
  mixing them. Every commit is compared; a sequence that produces a difference is shrunk and fails.
- **The key-list diff** has its own property test: random key arrays and edits; the diff applied to the after-state
  gives the before-state, the inverse gives the after-state, and the step's held memory is linear in the keys changed.

## 6. Targets, expectation, and what would stop me

- **Target (F-13 item 4):** a change to one entry commits in 50 ms p95 or less, release build, the plan's §6.2 scene.
- **Expected:** 10 to 20 ms p95 for a rename or a keyed rotation: the handler's own work (under 1 to 5 ms), the
  change records (1 to 4 ms), the cross-entry check (3 ms), the touched shards (about 1 ms), the revision log (about
  1 ms), the executor (about 1 ms). The release-to-commit rows of C6.1a's table (now 340 to 380 ms) should fall to the
  same plus the scene views' own part (under 40 ms).
- **What would stop me, and what I would do:**
  - a hidden whole-document walk the phase timers did not separate (the measurement found none above 1 ms outside the
    three named phases; the oracle's full path is test-only);
  - a single large entry (a 20,000-stroke drawing, E-73's case): its own parse, validation and serialization are
    proportional to that entry, not to the document; the target is stated for the plan's scene, and a drawing-heavy
    commit is measured and reported, not promised;
  - the verified diff of a large element (hundreds of keys) if its canonical serialization dominates: measured with the
    key-list diff; a channel-level shortcut would be a second step, reported first.
- **Persisted format and spec behaviour:** none changes. The index, the maps and the revision log are session data;
  undo history is session-only (a reopened project starts a new history; `persistence.rs` saves only the clean
  position); change records, revisions, `expectRev`, `doc.diff` and refusals are byte-for-byte what they are today (the
  oracle and the reviewer suites hold them). If the build shows otherwise, I stop and send the question.

## 7. Reviewer suites that pin the commit path (search rule)

Every reviewer suite that commits exercises the path's observable contracts; none pins how they are computed. The ones
that pin those contracts most directly, and stay unchanged:

- revisions, `expectRev` and `rev.conflict`: `c12_r1_contracts`, `c12_r2_contracts`, `c12_r1_stress`,
  `c12_r3_stress`, `c13_r3_persistence`, `c21_r2_contracts` (8 checks), `c23_r1_contracts`, `c31_r1_mutations`,
  `c32_r4_closure`, `c33_r1_contract`; MCP: `crates/mcp/tests/c14_r4_expect_rev.rs`, `c14_r4_closure`, `c14_r5_closure`;
- `doc.diff` over the revision log: `c12_r1_contracts`, `c12_r2_contracts`, `c12_r2_scale`, `c12_r3_contracts`,
  `c12_r4_closure`, `c21_r1_retention`;
- undo and redo, the history: `c13_r3_history_r1`, `c13_r3_history_r3`, `c32_r3_history`, `c52a_r1_history`
  (E-73's bound), and the history reads of `c42a_r1_review`, `c43a_r1_review` and the M4 and M5 rounds;
- the integrity refusals (`ref.dangling`, `arg.invalid` on a cross-entry rule): `tests/adversarial/c14-r1-mcp.py`,
  `c14-r2-mcp.py` and the M1 contract rounds.

They are run unchanged before the handoff; any that fails is a defect of the change (the oracle should have caught it),
not a test to edit.

## 8. Questions for the orchestrator

1. **The oracle's reach.** It runs in every debug build (all `cargo test` debug runs, which roughly doubles the commit
   cost in tests on large fixtures, still small) and behind a `commit-oracle` feature for release test jobs. Should CI
   add one release job with the feature on (the property test in release, larger sequences), or is the debug coverage
   enough?
2. **The cross-entry rules stay whole-document** (§4) while they cost 3 ms. Confirm, or ask for their restriction to the
   change records now.
3. **The key-list diff** changes the shape of undo patches for channel edits (one operation per changed key instead of
   one whole-array replace). Undo history is session-only and no read reports a step's size (`edit.history.get` lists
   label, origin, time and changed objects, unchanged), so the one observable effect is E-60/E-73's memory bound: the
   same 1 GiB of held steps keeps more steps of key edits before the oldest is discarded. Confirm that this is a
   declared behaviour change, not a spec question.
4. **The release-to-commit rows of C6.1a** are remeasured in C6.1p's handoff on the same scene and receipts; the C6.1a
   rows keep their numbers in C6.1a's handoff. Confirm that is where you want them.

## 9. As built (rulings F-21 to F-25), and where it departs from §3

- **The index** (`crates/model/src/document/index.rs`): one shard per entry (its objects in document order) as §3
  item 1 says, but the global lookups are **not** 256 hash shards of every object. Measured: a peg with about 100 keys
  per channel has local keys in every one of 256 shards, so replacing it copied the whole lookup (28 ms of a keyed
  rotation, twice). As built: a container-local key (`<channel>/<key>`, `<drawing>/<stroke>`) is found through its
  container's claim (it lives in the container's entry), so the global claims hold only plain keys (elements,
  channels, drawings, palettes and their styles, pens, scenes; a few thousand on the plan's scene); a plain local ID
  keeps only a count, and its keys while there are at most two (a wider lookup reads the entries: an ambiguous bare ID
  such as `"1"`, on the error path); both maps are two-level radix trees of 256 × 256 leaves behind `Arc`, so a change
  copies the leaves it touches and one table of 256 pointers per middle node. The answers equal the full build's
  (winner, local candidates and their order, duplicates, objects ahead), held by the oracle.
- **Stamping in place** (§3 item 2): `Document::restamp_derived_from` writes the stamped revisions into the copied
  shards of the stamped entries; the global lookups and the maps stay shared.
- **The maps** (§3 item 3): recomputed from the whole document (about 0.3 ms on the plan's scene) and, when equal to
  the previous revision's, shared with it, so a kept document holds no copy of its own.
- **The integrity check** (§3 item 4, F-22): unchanged (3 ms); the shape test holds it linear.
- **The revision log** (§3 item 5): `earlier_revs` reads only the entries holding an object stamped at the commit's
  revision (`Document::locations_with_rev`; it read every object of the document: 25 ms); the weight of a kept document
  counts its replaced entries at 3/5 of their JSON estimate (typed, measured by `c52a_history_size`), the maps it does
  not share, and, since round 1 (ruling F-30 item 1, C61P-R1S-03), **everything its structure holds alone**: its own
  entry collection trees and validated-entry map, and its object index's own entry tree, radix tables, cross-claim map,
  and the leaves and shards its neighbour does not share (`Document::structure_owned_beside`,
  `Document::index_owned_beside`; `session::structure_weight`). On 20,000 small entries a kept document holds about
  3.4 MB and the estimate is 0.99 of what the allocator shows (`c61p_index_weight`). **The history's snapshot step**
  (a checkpoint restore) counts what the history holds alone (ruling F-38 item 1, C61P-R2-02): the replaced
  document's entries, index and maps beside the restored one, and the collection trees each boxed clone copies; the
  restored document is the live one, shared. Round 1 counted both documents beside each other, 1.57 times what the
  history held; now 0.99 (the reviewer's `c61p_r2_memory`). **The memory total is not a running sum** (§3 item 5 said it would be): the log sums its records'
  weights afresh at each commit (`OpenProject::fit_log_budget`), 0.019 ms at 10,000 records
  (`c61p_measurements::log_budget_accounting_at_ten_thousand_records`), so the sum was not built (F-30 item 5).
- **The key-list diff** (§3 item 6): **not built**; its premise does not hold for adding or removing keys (§10; ruling
  F-27 dropped it).
- **No observable order from a hash map** (F-25 item 1): `Document::locations()` iterates entries in package order and
  each entry's objects in document order (it iterated a `HashMap`). No product answer follows that order:
  `doc.object.find` sorts by canonical path (AG-06), select-all sorts in the drawing, library and function-editor
  contexts, and snapshot stamping uses it internally; the change removed a per-process order from those traversals.
  The two-process test compares every output of a sequence whose steps must all succeed (round 1, C61P-R1S-05).

## 10. Found while building: the key-list diff's premise

The undo record of an `anim.key.add` is already one operation per key: `change::diff_json` diffs a list of identified
children by ID when its length changes (`keyed_array_diff`, M1 C1.2). Measured on 2,500 keys added to one peg, one
frame each (`c61p_measurements`): the history counts 4.8 MB for its 1,000 kept steps, about 4.8 KB a step, flat. What
grows with the keys is (a) the command's own cost, linear in the keys present (14.6 ms a key at 500 keys, 78 ms at
2,500: parsing, validating and serializing the whole element), and (b) the revision log's kept documents, each holding
its own copy of the growing element (bounded at 256 MiB by E-73). A key-list diff as §3 item 6 describes would change
nothing measurable; the question goes to the orchestrator with the C6.1p handoff.
