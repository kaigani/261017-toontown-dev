# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`.

## 2026-12-04 · C6.2a, design note 6 (the Motion tool, the function editor's state and plot)

Three questions before the code of those parts; the work goes on meanwhile with what they do not touch.

1. A click on a keyframe in the scene views selects it without moving the current frame (Previous / Next move it, 05
   §9.6)? Proposed: yes.
2. `anim.functionEditor.get`'s declared result has no Sync field and types `view` as a string: carry `sync` inside the
   `view` JSON string, or raise a spec issue for `sync: bool` and `view` as an object (Spec A is the user's)?
3. The Motion tool's drag previews the path through a host read (`scene_path_preview`), as F-33 rules for the plot?

Details: `reviews/M6-design-motion-tool-function-editor.md` §2-§5 and §8.
