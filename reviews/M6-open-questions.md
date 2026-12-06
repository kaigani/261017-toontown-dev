# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-06 — F-88 (C6.2b fix round): refusing `edit.cutSpecial` in the staging context disables the window's Cut Special

F-88 says an agent's `edit.cutSpecial` in the staging context refuses and the window is unaffected. But the native
Edit › Cut Special item takes its enabled state from the kernel's availability of `edit.cutSpecial {}`, which is the
command's precheck run as the user (`desktop/src-tauri/src/menu.rs` `facts`). A precheck that refuses in the staging
context greys the item out there, so the person cannot reach "Cut Channel Keys" from the Edit menu or its key. The
precheck must equal the handler (D-35; "declared is not honoured"), so the two cannot differ.

- **(a) By origin (proposed).** The precheck and the handler both refuse only for an agent's call (`Origin::Agent`),
  with the message naming `anim.channel.cut`. The user's reference stays enabled. The window never sends
  `edit.cutSpecial` in the staging context: it opens the channel dialog and sends `anim.channel.cut`. Small, matches
  F-88's "an agent's", and the precheck still equals the handler for each origin.
- **(b) For every origin**, with the menu item's availability in the staging context completed by the kernel to
  `anim.channel.cut` (the availability answer's `commandId` and `dialog: true`: the channels are collected by the
  dialog). Larger: a reference completion that changes the command.
- **(c) For every origin**, with the item greyed in the staging context and a separate "Cut Channel Keys…" item (scene
  views' menu and Animation menu) bound to `anim.channel.cut`. This changes the window.

Until the ruling I build nothing for F-88 and continue with the rest of the fix round.
