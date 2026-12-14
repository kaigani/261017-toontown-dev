# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4 (`reviews/M7-C7.1-plan.md` §13).

## Q4 — The palette file commands pass 100 ms but are actions in spec A (SI-256; not a stop)

- **Measured** (release build, workstation, median of five): import takes 506 ms for 10,000 swatches (G-6), 3.6 s at
  the 65,536 bound, and 531 ms for one 4,096-square texture. Export takes 139 ms for 10,000 swatches and 0.9 s at the
  bound.
- **The conflict:** F-134 asks for a job with progress and a Cancel. Spec A declares both commands `action`, and only
  the user edits spec A (D-57).
- **Interim, built on (not a stop):**
  - Both stay atomic actions. Nothing is staged until the whole file is read and checked.
  - The window's dialog stays open while the call runs, with an indeterminate progress line and no Cancel. It cannot
    be dismissed meanwhile (E-53).
  - Proposed for the user's spec A list: both as `job` (`plan/spec-issues.md`, the M7 table).
  - The import's texture decode goes to M11 C11.1's performance list.
- **Please rule:** (a) the interim until the user decides; or (b) another form you prefer (for example, the window
  calls the action from a background thread with a Cancel that discards the result when it arrives; that would be a
  window-only Cancel, and the executor would still finish the work).

## Q5 — `colour.usage.list`'s first call passes 100 ms on a large project (SI-262; not a stop)

- **Measured** (release, pinned): 1,000 drawings, 10,000 painted zones. The first call takes 157 ms on the performance
  cores and 262 ms on the efficiency cores. Later calls, which reuse the uses kept per drawing, take 12.7 and 22.2 ms
  p95, within plan §6's 100 ms.
- **The conflict:** F-134 asks for a job; spec A declares a query (D-57).
- **Interim, built on (not a stop):** a query. The window asks only when a person asks to see usage, and shows its busy
  line during the first call (C7.1b).
- **Please rule:** (a) the interim until the user decides; or (b) warm the kept uses in the background after a
  project opens (a job of its own, cancelled by any command), so that no person's request pays the first call.

