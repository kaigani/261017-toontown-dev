# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-05, C6.2b, the function editor's key selection: the plot has no key references (not a stop)

The editor's selected frames follow the `functionEditor` context's selection of key objects
(`function_editor.rs` `follow`, C62A-R1S-03), and `edit.copy` takes the same references
(`…/channel:"rotation"/key:"12"`). The window can read no key reference: `function_plot`'s key points, and
`anim.function.get`'s and `anim.key.list`'s keys, give frames and values only. Composing the reference in the window
would mean guessing its format and its frame (the key's own element frame against the plot's scene frame; a path
projection's keyframes belong to `position`). Proposed: `function_plot` (a host read, not a registry command) answers
each key point's object `id`, from the kernel's own lookup, and the plot's click selects with `edit.selection.set
{context: "functionEditor", ids}`. Built meanwhile: the rest of the panel, with the selection in one function.

