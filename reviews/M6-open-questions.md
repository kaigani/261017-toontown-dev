# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-05, C6.1c item 3, the native menu's description on macOS (not a stop: Windows built meanwhile)

F-56 rules an `NSMenuDelegate` highlight (`menu:willHighlightItem:`) feeding the status bar on macOS. With objc2 a class
that implements the delegate protocol is declared with `define_class!`, whose protocol `impl` and method bodies are
`unsafe` (Objective-C runtime calls). The product's one `unsafe` exception is D-59's, for the Windows `menu_hint` module
only. Proposed: extend D-59's exception to a macOS `menu_hint::macos` delegate under the same conditions (every unsafe
block states its invariant; no pointer outlives its callback; a failure degrades to no description). Without it, macOS
keeps its tool tips and shows no description (the alternative the design note's question 1 named). The Windows path
(`WM_MENUSELECT`) and the shared text and mapping are built now.
