# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

- **2026-12-13, C6.3 fix pass, a Cancel during a skin's preparation (a stop; work continues meanwhile).** The 600-bone
  window row (`reviews/evidence/M6-C6.3b-r2/skin-job-window`) cancels its first job by a real pointer click during
  "Preparing the skin". The cancelled notice came 39.6 s later, when the tessellation returned. A later job (the
  records cached by their key) cancels at once. Design note 12 §12 states that the tessellation is not divided. The
  40 s is one stroke at the highest quality, filled as one non-zero path.
  - **(a) Accept as stated**, the progress window's step saying "Preparing the skin" while it waits.
  - **(b) Make the preparation interruptible.** That means dividing one stroke's fill (which changes how a record's
    union is built, in both the kernel and the view) or making the fill itself faster for a dense outline.

  Both are more than an hour, and (b) touches the export's geometry. **The proposal: (a) for this round**, with the
  latency stated in the handoff, and (b) as a later item with the tessellator's cost.
- **2026-12-13, C6.3 fix pass, F-125 and F-126's raster row (built on the proposal, not a stop).** The tolerances stand
  as written: 2 levels, a 2-pixel band, 32 for the outline, 90 per cent. What the row judges changed after its first
  run on the release build. That run's images and JSON are kept in `reviews/evidence/M6-C6.3b-r2/raster-first-run/`.
  - **The fold's colour difference is the pencil line.** At the bend the rectangle's folded side runs inside the
    skin, so the colour test judged a line the two rasterisers antialias differently (34 to 49 levels; C6.3b's opaque
    bends were reported at 43 to 51 with the fold fix nowhere in sight). With the stencil, translucent bends dropped
    from 2,200-2,700 such pixels to the opaque bends' 230-290.
  - **The band now covers the 2 pixels around either image's line, and the line is judged on position** (every line
    pixel within 2 of the other image's). A line pixel is one further than the colour tolerance from every
    fill-background mix. A double-covered translucent area is such a pixel in the view alone, and it fails the
    position test.
  - **The line is 6 drawing units, not 2** (0.8 pixels). Near the joint the fold still compresses it below a pixel:
    there the view's 4 samples give 2 of 4 and the kernel's exact coverage 0.15 to 0.3, with the positions alike.
  - **The outline is judged against the kernel's line, not the skin's edge.** At the bend the outline correctly
    follows the folded side inside the skin. At rest the selection tool's box hid the outline's sides, so the row uses
    the Grabber (no furniture). The kernel's line pixels under box highlighting's ring (a third capture with nothing
    selected) are left out. Each bend case carries a control that must fail: the rest outline judged against the
    bend's export (57 to 64 px off).
  - **The outline wait now accepts the plain outline kept resident as the undeformed fallback**, which is not drawn.

  Details: the script's docstring (`scripts/c63b-skin-raster.py`).

- **2026-12-13, C6.3 fix pass, F-126 (built on the proposal, not a stop).** canvas-format §19.7 as first written drew a
  skin's outline entry undeformed while a new pose loads. During playback or a bone drag that flickers between
  undeformed and deformed at every pose. So the window keeps the last pose loaded until the new one arrives, as a
  skin keeps its last vertices while a new stamp loads (F-130 item 1). It still draws undeformed when no pose has
  loaded or the pose failed. Details: canvas-format §19.7; design note 12 §11 (as built).
