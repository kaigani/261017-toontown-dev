# M7 design note 3: the colour window (C7.1b)

Status: written before C7.1b code. No approval needed (plan §10). It builds on design note 1 (the colour kernel,
`reviews/M7-design-colour-kernel.md`) and design note 2 (the Edit Texture tool, `reviews/M7-design-edit-texture.md`).
Rulings G-1 to G-9 are in `reviews/M7-C7.1-plan.md` §13. Spec references are to `spec/03_colour.md` unless named.

## 1. What the spec asks of the window

| Spec | Lines | Requirement |
|---|---|---|
| §2.1, §2.2 | 179-197 | A dockable Colour view. It has a palette selector, a style selector, the swatch commands, the swatch list, and a context menu with every colour, palette and style command, reached by right-click and by a menu button. |
| §2.3 | 199-212 | Chips drawn over a checker. Rows with names, or a wrapping grid with tooltips. A click makes the swatch current and recolours a selection. A double-click edits. A drag reorders. One current swatch. Live updates by any path. |
| §2.5 | 224-240 | Enablement, with disabled commands answering their codes. |
| §3.1-§3.4, §3.6, §3.7 | 247-310 | The name prompts stay open on `colour.nameEmpty` / `colour.nameExists`. A confirmation for Delete Palette. The import file choice. The export chooser: check boxes, select-all and clear-all, the overwrite question. |
| §4.5, §4.6 | 338-396 | The tint dialogs: sliders kept in step with numeric fields, typed values clamped, a live preview on the artwork, OK commits one step, Cancel reverts. |
| §5.2 | 409-417 | Add Texture's file choice, with the last folder remembered. |
| §6 | 453-524 | The colour editor: a floating, modeless window that re-targets to the selected swatch. Re-targeting and closing commit. Live changes to the artwork. The gradient bar's gestures. The one chooser for every colour field. Texture properties. |
| §8.7 | 659-676 | The Edit Texture handles in the views; Copy and Paste Fill Mapping in the canvas context menu. |
| 01 §5 | — | Docking, floating and workspaces, as every panel (M4). |

## 2. Kernel additions in C7.1b

- **SI-254 settled.** `colour.swatchNames.set` joins the host's toggle reader (`host.rs` `toggle_fill`, `("visible",
  !names_visible)`). Its menu item and button then carry the check mark that every toggle carries, from the same
  availability answer. That answer is the one an attached agent reads in `inspect_ui`. The `shell.colourNames` notice
  stays, so a window updates without a re-read. No spec A addition is needed for the window. The query for a headless
  agent stays on the user's list (SI-254).
- **The colour preview relay** (§4.2): a host call `colour_preview {colourId, styleId, value | null}`. It stores
  nothing in the kernel and emits the window event `colour-preview` to every window. It is a host relay, as the agent
  input events are (`attached.rs`), not a command: it changes no state that an agent reads, so condition 1 of G-5
  holds by construction.
- Nothing else. Every panel action is an existing C7.1a command.

## 3. The Colour panel (`desktop/src/colour/ColourPanel.tsx`)

### 3.1 Layout

From the top:
- a header row: the palette selector, the style selector, and the menu button (⋯), which opens the panel's context
  menu;
- a button row: Add Colour, Add Texture, Edit Colour, Delete Colour, Show/Hide Names;
- the swatch list.

Every control is **disabled, never hidden**, when its command is unavailable (the availability answer, with its reason
as the tooltip; §2.5's rules are the kernel's prechecks). The palette and style lists too (ruling G-27 item 4): the
kernel's reason, or that no project is open.

The window's other lists were looked at for the same gap. Of its 29 other lists, seven can be disabled and gave no
reason: FOV mode (camera), Type (Element page), Influence type and Vector quality (bones and skeleton), Apply pivot to
(peg), and on the toolbar Grid type and Previous and Next drawings (which showed their name as their tip while
disabled). They now show the kernel's reason, as the fields beside them do. The colour editor's Kind is disabled only
until the swatch's first read. The rest are never disabled, or already say why.

### 3.2 Reads (one state, one answer)

- **Four reads, in the panel's own hook** (`colour/useColourPanel.ts`; built in step 2a). The panel is their only
  reader, so they are not store slices:
  - the palette list: `colour.palette.list` (visible palettes in order);
  - the shown palette: `colour.palette.get {paletteId}` of the current palette only. It asks for thumbnails
    (`thumbnails: true, thumbnailSize: 40`) only when the palette holds a texture: the kernel renders a thumbnail for
    every swatch it is asked for, solids included;
  - the current colour: `colour.current.get`;
  - the scene's styles: `colour.sceneStyles.get`.
  The swatches and the styles of the shown palette are asked for together (G-21 item 4).
  Each read kind has its own read gate (an answer applies only when newest) and its own queue (at most one more read
  in flight). The panel subscribes, reads, and reads again once subscribed.
- **Re-reads by event, only what changed** (memory rule: one-command engine queues re-reads; `colourModel.readsFor`):
  - `colour.palette.changed` re-reads the list and the current colour, and the shown palette when it is named;
  - `colour.swatch.changed` `edited` or `moved` in the shown palette reads that swatch alone, `colour.swatch.get`, and
    puts it in the list (ruling G-21 item 4; before it, one swatch's change re-read a 10,000-swatch palette). An edit
    keeps its place. A move takes the answered index, only when the answer is of the revision the move was made at
    (`doc.changed` comes before its step's colour events). The palette is read whole when that does not hold, when more
    than one swatch moved, when more than 8 changed, or when a texture's answer has no picture. It is also read whole
    when the event is not the only swatch event of its revision (ruling G-25 item 1): a batch that moves two swatches
    tells both at one revision, the first one's read may already be out when the second arrives, and each answer's
    index then counts both moves. A call that never reached the kernel counts as a refused one (item 13);
  - `colour.swatch.changed` `created` or `deleted` re-reads the shown palette, the list's count and the current colour;
    in another palette, the list only;
  - `colour.style.changed` re-reads the list and the scene styles, and the shown palette and the current colour when it
    names the shown palette;
  - `colour.sceneStyle.changed` re-reads the scene styles, and the current colour and the shown palette when it names it;
  - `colour.current.changed` re-reads the current colour, and the palette and list when it names another palette;
  - a change of the current scene (`app.state.changed` naming `scene`) re-reads the scene styles, the current colour and
    the shown palette; `project.opened` and `project.closed` re-read all four.
  - Undo, redo, tints, imports and agents all arrive as these events (§2.3 "live updates").
- No second copy: the selected swatch **is** the current colour (§2.3 "one current swatch").

### 3.3 The swatch list

- **Virtualised from the start** (ruling G-6). Only the rows or grid cells in view are mounted. A 10,000-swatch
  palette mounts in the time of its visible rows. C7.1b reports the mount, a scroll and a commit as figures (G-6).
- **Chips**, drawn by the window from the swatch's value (`colourModel.chipBackground`), over a checker pattern:
  - solid: a filled rectangle;
  - linear: a left-to-right gradient of the stops;
  - radial: rings from the centre;
  - texture: the thumbnail from `colour.palette.get`'s thumbnails (the only chip the kernel draws).
  Each chip shows the value of the current scene's style.
- **Names shown:** rows of chip and name. **Names hidden:** a wrapping grid, the name as a tooltip.
- **Click:** `colour.current.set {colourId}`. When the drawing selection holds objects, it is followed by
  `colour.selection.apply {colourId}`: two commands, as 03 §16.1 item 9 states, and one undo step (the recolour;
  setting the current colour is not undoable).
- **Double-click:** `colour.editor.open {colourId}`.
- **Drag:** reorders. The drop sends one `colour.swatch.move {colourId, index}` ("Move Colour"). Click versus drag is
  decided as the Exposure Sheet's element list decides it: a drop on the swatch's own place is a click, and a drop on
  another place is a move. The swatch is fixed by its id at the press: a list read again during the drag moves that
  swatch, and when it is gone nothing is sent (ruling G-25 item 3). A release outside the list's rectangle cancels the
  move, and the drop mark goes while the pointer is outside (item 4). Both gestures are rows of
  `window-gestures.json` (`colour:swatchMove`, `colour:swatchRecolour`).
- **Keyboard:** arrows move the current swatch; Enter edits; Delete deletes (through the same commands). Delete does what
  the Delete Colour button does, and nothing while the button is disabled; it never reaches the drawing's selection
  (ruling G-25 item 5).
- **The editor's pending value** (03 line 486; ruling G-25 item 10): a chip shows it while the editor holds one for the
  style the panel shows, from the same relay the canvases draw from (`canvas/colourPreview.ts`). Nothing of the kernel's
  changes. After a commit the chip keeps it until the palette has been read again, so it does not go back to the old
  colour for a moment.

### 3.4 Selectors, prompts and dialogs

| Action | Command | Dialog |
|---|---|---|
| Choose a palette | `colour.palette.select` | — |
| Choose a style | `colour.style.select` ("Style Change") | — |
| New / Rename Palette, Rename Style | `colour.palette.create` / `.rename`, `colour.style.rename` | The name prompt. It stays open on `colour.nameEmpty` / `colour.nameExists`, with the refusal shown under the field (`FieldRefusal`). New Palette suggests `Palette N`, the smallest N no palette has when it opens, hidden palettes counted (03 line 249; ruling G-25 item 7). A prefilled name is selected at open (03 line 266; item 8). |
| Duplicate Palette, Duplicate Style | `colour.palette.duplicate`, `colour.style.duplicate` | none: the kernel names the copy (`<name> 2`, `Style N`). There is no New Style command; a style is added by duplicating one. |

Every one-line prompt of `TextDialog` (`timeline/dialogs.tsx`) opens with its text selected, so these earlier ones
changed too: Rename Element (Timeline and the menu bar), Rename Drawing and Rename Image, Marker Colour and Background
Colour. The notes (Element Note, Cell Note) are multi-line and keep their caret: their text is edited, not replaced. The
workspace prompts are another component (`NamePrompt`) and are unchanged.

| Action | Command | Dialog |
|---|---|---|
| Delete Palette | `colour.palette.delete {confirm}` | Sent without `confirm` first: the kernel's `needs_confirmation` answer names the palette, its styles and the uses left. The question shows that summary, with Cancel the default (D-49); Delete sends the call again with `confirm: true`. |
| Delete Style | `colour.style.delete` | none (03 §4.4: undoable) |
| Import Palette | `colour.palette.import {path, onIdConflict: "copy"}` | The system file choice (`.animpal`). The window always imports as copies (03 §3.6 item 4); no dialog asks about the id policy, which stays an agent's parameter. |
| Export Palette | `colour.palette.export {paletteIds, path, overwrite}` | The chooser: every visible palette with a check box, the current one checked, Select all and Clear all, OK disabled with none checked. Then the save choice, with `.animpal` appended. The system save choice asks before it returns an existing file, and its No keeps the choice open (03 §3.7's "No returns to the choice"); its path is written with `overwrite: true` and no second question (one replacement decision per operation, ruling D-49 item 1). `colour.fileExists` stays the agents' refusal. Changed at step 6 (the first build asked again after the system choice): built on the proposal, not a stop. |
| Add Texture | `colour.swatch.create {kind: "texture", image}` | The system file choice, starting in the last folder used. The folder is kept in the window's local storage (`tt.colour.textureFolder`): it is a preference of this machine, not of the document or the workspace. |
| Replace Uses of a Colour | `colour.recolour.apply {fromColourId, toColourId}` | Pick the colour that replaces the current one from the shown palette. The menu item declares the complete call the dialog sends by default (the first other swatch), so its availability is that call's; choosing it opens the dialog (`onSelect`). With no other swatch it is disabled with that reason, asked of no one. Changed at step 6 (the item declared `fromColourId` alone, which the kernel's precheck rightly refuses, so it was never enabled): built on the proposal, not a stop. |
| Missing Colours | `colour.missing.list`, then `colour.recovery.run {all: true}` | The colours that drawings use and no palette holds, with Recover Colours. Recover Colours is available whenever a colour is missing: recovery recreates a colour without a recovery copy as the placeholder "Deleted colour" (03 §11.2). Changed at step 6 (it was disabled unless some colour had a copy). |

The import and export dialogs follow ruling G-11 (SI-256): both commands stay atomic actions, so the dialog stays open
with an indeterminate busy line and no Cancel while the call runs, and cannot be dismissed meanwhile.

### 3.5 The context menu

It goes through the one context-menu component (`shell/ContextMenu.tsx`) and its model. It holds every command of
§3.4, Edit / Add / Delete Colour, Tint Offset, Tint Blend, Import, Export, Replace Uses, Missing Colours and Recover
Colours, Auto Colour Update and Show Colour Names (both checked from the toggle reader, §2). The same menu opens from
the menu button.

### 3.6 The list queries (step 4a, written before its code)

Three queries of C7.1a are still deferred to the panel. Each gets the place its declaration names (`gui`), and the
panel's reads change as follows.

- **The swatch list reads `colour.swatch.list {paletteId}`** (03 §2.2: "shown with the values of the current scene's
  style"). The kernel resolves the scene's style and names it in the answer (`styleId`); the chips draw that style's
  value. The window no longer joins the scene styles to a palette's values itself, so the list and an agent's call
  cannot disagree about which style is shown. `colour.palette.get` stays only for the thumbnails, read with them
  only while the palette holds a texture (§3.2's rule), and merged by colour id; the palette list gives the name.
- **The style selector reads `colour.style.list {paletteId}`**: the styles in order, each option's tooltip naming
  how many scenes use it ("Used by 2 scenes", "Not used by a scene"). It is read with the shown palette, on the same
  events (§3.2: a style or scene-style change naming the palette, a scene change, an open or close).
- **A swatch's usage tooltip reads `colour.usage.list {colourId}`**. A pointer that rests on a swatch for 600 ms
  asks once; the line under the list says "Counting uses of <name>..." while the call runs (G-12: the first call over
  a large project may take a few hundred milliseconds; it stays a query) and then "<name>: N uses in M drawings" or
  "<name>: not used". Leaving the swatch, or another swatch, drops the line; a late answer for a swatch the pointer
  left is dropped by its read gate. The line is a `status` region, so a reader announces it. Hover is GUI-only
  (`hover`); the read is the query itself, so `reads.json` names it under the panel.
- **Tests (Vitest):** the list draws the answer's style, not the scene-style read's (a control that joins them
  fails); the style options carry the scene counts; the rest of the hover row: the count, the busy line, a late
  answer dropped, no read before 600 ms. The panel's re-read tests count `colour.swatch.list` where they counted
  `colour.palette.get`.
- **As built (step 4a).** `useColourPanel.ts` reads the list queries; `useSwatchUsage.ts` holds the usage line
  (`colour.usage`, a `status` paragraph under the list). The parity collector adds the surface `float:colour:usage`
  (the pointer resting on a swatch), whose one read is `colour.usage.list`. The three deferred entries are gone; two
  of C7.1 remain (`colour.fillMapping.get` and `.set`, the Edit Texture tool, §6). The panel also gained its
  stylesheet rules (the list scrolls inside the panel; the current swatch is outlined). Four controls each failed one
  test: chips joined to the scene-style read, no read gate on the usage answer, no rest delay, and options without
  their scene counts.

## 4. The colour editor

### 4.1 Where it lives

The editor is a separate OS window, labelled `colour-editor`, as 03 §6.3 says ("a floating, modeless window"). It is
the floating-window mechanism of M4 (design note "floating panels as separate windows"): the same bundle loads with
`?surface=colourEditor`. The kernel decides whether it is open (`colour.editor.open` / `close`;
`shell.colourEditor`) and the host reconciles the OS window, as it does for floats.

Its place and size are remembered across launches, as a float's are (ruling G-25 item 12). A float is a panel, so its
geometry is the kernel's (`window.panel.set`). The editor is not a panel and spec A has no member for its place, so the
host keeps it: with the remembered settings, at each close (`ExecutorHandle::remember_colour_editor_place`), read at the
first open of a run. A place whose title bar is on no screen now is not used; the editor then opens at its first place:
beside the Colour panel's column of the default layout, so that the swatches stay within reach (03 §6.3), and wholly on
the screen the main window is on (ruling G-34 item 6; a screen left of or above the first one has negative coordinates).
It belongs to the main window: it stays above it when the person clicks a swatch there, and is minimised with it.

### 4.2 The pending value and the preview (ruling G-5, the reduced form)

- **One owner.** The editor's webview holds the pending value `(colourId, styleId, value)`. Each change (a drag move,
  a typed number, a stop move) updates it and calls the relay `colour_preview` (§2). Every window applies the relayed
  value to its canvases, the editor's own chips included.
- **One session is one step** (03 lines 424-425; finding C71B-R1B-03 of live session B). The first build sent the name
  and the Deformable flag at once, as commands of their own, so one session made up to three steps and Cancel did not
  take the name or the flag back. They are now pending with the value: the close sends one `colour.swatch.set` with
  whatever changed, and Cancel drops all of it. The kernel names the step: "Edit Colour", or "Change Deformable
  Attribute" when the flag alone changed (03 §15.2).
  - The name is judged by the kernel when the field is left or Enter is pressed (a dry run of the same command). A
    refused name shows its reason under the field. It is never sent, so the swatch keeps its name and the colour is
    still committed. When the editor closes another way or moves to another swatch, the main window says that the name
    was not kept.
  - **A commit refused on the way out** (ruling G-34 item 3). When the kernel refuses the commit of a close or a
    re-target, the edit is dropped and the main window shows a notice (`colour.editRefused`) with the swatch's name and
    the kernel's message, sent through the host (`colour_editor_refused`). The same holds for a refused name, and for the
    commit a Cancel sends to put the swatch back. A message in the editor's own window would go with the window, or
    stand beside another swatch. A commit refused while the editor stays on its swatch (a kind switch) is shown in the
    editor, as before.
    OK with a refused name keeps the editor open, with the focus in the field.
  - **Kind and Shape** (ruling G-28 item 2) send their `colour.swatch.set {kind}` at once, after committing what is
    pending: the kernel converts the value of every style, and a solid drawn as a gradient needs mappings the canvases do
    not have until the document changes. (The other form, a pending kind, would have the window convert the styles by a
    second copy of the kernel's rule.) **The session is still one step:** the kernel joins the commits of one editor
    session into one history entry (its run key is the colour and the session, `history::EDITOR_RUN`). A session whose
    last commit leaves the swatch as the session found it leaves no entry.
  - **A commit names its session** (ruling G-34 item 1). Every target the editor takes is a new session with its own
    number. The kernel tells the number with the target (`session` in `shell.colourEditor` and in the host's kept
    target), and the window sends it back beside each `colour.swatch.set` it makes in that session, as
    `editorSession` of the `run_command` request. It is host data, not a parameter: the command's schema does not show
    it, an agent's call cannot carry it, and the host takes it from the editor's window only. The kernel joins a call to
    the session it names and to no other, however many targets later it comes. A person's edit of the same swatch from
    the panel names none and is a step of its own. The first build guessed the session from the colour and the style.
  - **Cancel** drops the pending edit, then sends the swatch back as the session found it, its kind and every style's
    value, which the join turns into no step at all.
  - **Another change between two commits of a session** (an agent's, an undo) ends the join: the entries on its two sides
    stay apart, each undone on its own. If it changed this swatch, the window forgets what the session had committed, so a
    Cancel after it sends nothing back over the other's change; a pending edit it touches is dropped with its line.
- **The editor follows the selected swatch** (03 lines 487-489; finding C71B-R1B-02). The first build re-targeted only
  at Edit Colour. The rule is the kernel's (`colour_ui::follow`): after a call that moved the current colour while the
  editor is open (a click or an arrow key in the list, the dropper, Add Colour, an agent's `colour.current.set`), the
  target becomes the new current swatch, and the window commits the edit to the colour it was made on. When no colour is
  current after the call, the editor commits and closes (`{open: false, commit: true}`); a deletion of the target keeps
  its own rule. `shell.colourEditor` then carries `follow: true`, and the host moves its
  target without raising the editor's window, so the keyboard stays in the panel. An editor opened by id on another
  swatch than the current one stays there until a swatch is selected.
- **Substitution in a canvas** (`canvas/colourPreview.ts`):
  - a solid replaces the scene answer's `colours[colourId]` entry for drawing;
  - a gradient replaces the stops of every gradient record whose slot names the colour;
  - the substitution is a map the renderer reads before the scene answer. A `null` relay clears it.
- **Condition 1 (never in the document):** the relay writes nothing to the kernel. Reads, renders, export and save
  answer the committed value (tested in the kernel in C7.1a; C7.1b adds a row that drags, then reads `colour.swatch.get`
  and a final-renderer frame).
- **Condition 2 (an agent's close commits what is shown):** on `shell.colourEditor {open: false, commit: true}` the
  owner sends one `colour.swatch.set` with the value it holds, then relays `null`. `commit: false` relays `null` only.
  Re-targeting, closing the window, and OK commit the same way. Cancel restores the value at the last re-target:
  it relays `null` and sends nothing.
- **Condition 3 (a change by anyone drops it):** for the value, the name and the flag alike, when the one pending was
  changed elsewhere. The edit is one, so all of it goes. The owner subscribes to `colour.swatch.changed`, `colour.style.changed`
  and `colour.palette.changed`. An event naming the target's colour, style or palette drops the pending edit. It
  relays `null` and shows the line "The colour was changed elsewhere; your edit was dropped". A deletion closes the
  editor with "The colour was deleted".
- **A change of the target's style in the scene** (`colour.sceneStyle.changed` naming the target's palette, or a change
  of scene): the pending value belongs to the style it was made in. The owner commits it to that style, as a re-target
  does, then follows the new style; a pending edit is never moved to another style. The kernel re-targets here too
  (`follow: true`); the editor's window no longer asks for it.
- **Condition 4 (undo and redo):** undo and redo are document changes. They drop the pending edit only through
  condition 3.
- **No pending edit after a crash of the editor's webview:** the host relays `null` when the window closes.
- **A quit, a close, and what replaces the project (New, Open, a recovery, a backup; ruling G-25 item 11).** The edit is
  not in the document, so the document cannot say it is there. The window first closes the editor with
  `commit: true`, waits until the editor's window has relayed `null` (its commit has been answered; at most 2.5 s), reads
  the state again, and only then asks the unsaved-changes question (`colour/settleEditor.ts`). Cancel at the question
  leaves the project open, the editor closed and the edit committed. An agent's `project.close` or `app.quit` saves and
  asks nothing of the editor, and the pending edit is dropped with its project.
- **A Save with a pending edit** saves the committed document and leaves the edit pending and the editor open. The edit
  is not yet a change of the project, and a Save that made one would add an undo step the person did not finish.

### 4.3 Controls (03 §6.2)

- Name, Kind (Solid / Gradient), Shape (Linear / Radial; disabled for a solid, as the gradient bar is, with the reason on
  them), the gradient bar, the colour area and its slider, the model
  panel (RGB and HSV, each component with an axis selector and a numeric field), Alpha, the new and previous chips,
  Deformable, OK and Cancel.
- **Alpha** has a slider beside its field (03 line 473; ruling G-25 item 9), in every surface that shares the pickers.
- **The previous chip** is a button (03 line 474; ruling G-25 item 6). It shows the value the swatch had when the editor
  last targeted it, and goes back to it: a whole gradient, not the selected stop alone. With nothing committed since, the
  pending edit goes and no step is made. When the swatch was changed and committed meanwhile, going back is a change of
  its own, committed at once, so no edit is left pending either way. A change of the swatch's kind starts it anew, since
  a solid cannot be put back into a gradient. In the chooser it goes back to the field's colour.
- **Every component is named in sight**, by a letter beside its field, and the controls have their styles. Found while
  building the fix round: the first build named them to a screen reader only, and the editor's classes had no style rule,
  so the chips had no size and the colour area's marker no place. Live session A found the rest in the window (ruling
  G-28 item 4): the chips lie over a checker, the fields are grouped and titled RGB and HSV, the area's picture fills it,
  and the layout check below keeps it so.
- Ranges: R, G, B and alpha 0-255; H 0-359; S and V 0-100. Typed values outside a range are clamped. The numeric
  fields are the shared `NumericField`.
- **The gradient bar** (`GradientBar.tsx`, 03 §6.4):
  - a click on a stop selects it; the colour controls then edit that stop;
  - a click just below the bar adds a stop with the gradient's colour there, and selects it;
  - a sideways drag moves the stop, clamped to 0-1, with the list kept sorted;
  - a drag away from the bar removes the stop, unless only two remain.
  The selected stop is tracked by the stable stop index (03 §1.4; design note 1 §5.5) across re-sorting. Every gesture
  changes the pending value only.
  As built (C7.1b step 3c):
  - The stop is fixed at the press. Click or drag is the kernel's click path (3 pixels).
  - Each move derives the value from the value at the press, so a held drag shows what its release leaves.
  - A stop dragged away stays drawn, marked removed, until the release, because its button holds the pointer. Buttons
    are in index order, placed by position, so passing another stop moves no node.
  - Escape during a drag, or a lost pointer, restores the value at the press. Escape is caught before the editor's
    Cancel.
  - Keys on a stop: Left and Right move it by 0.01 (Shift: 0.1). Delete removes it.
  - Adding stops past the kernel's 256 is refused at the add row, with the reason in its tooltip.
  - Positions are kept to a thousandth.
  - A change back to the committed value leaves no pending edit, so it makes no step.
  - The kernel answers stops numbered in position order. The editor keeps its own numbering when the answer is the
    value it sent, so the selected stop stays selected across a commit.
- **Kind switches** follow 03 §6.4 through `colour.swatch.set {kind}`. The kernel converts every style (design note 1
  §4.4); §4.2 says how a switch belongs to its session. Gradient takes the shape last chosen, linear at first.

**The layout check** (ruling G-28 item 4; `scripts/c71b-layout-check.py`, `desktop/src/diagnostics/LayoutCheck.tsx` and
`layoutRules.ts`, diagnostics builds only). The application opens every window, dialog and chooser of C7.1 and judges each
control in it: at least 8 px a side; a visible name beside, above or under it, or its shown group's; wholly inside its
window once scrolled to; nothing over its middle. The editor is judged for a solid, a gradient and a texture at its first
and its least size, the main window at 100 and 150 percent, and the chooser also in the Properties panel floating 260 and
160 wide (ruling G-34 item 5). In both forms of the editor's window the content scrolls and the messages and OK and Cancel
under it do not (ruling G-37 item 3), so the check also has a name refused at both sizes and wants the two buttons in the
window as it stands, with nothing scrolled. The last row puts the first build's defects back and must
fail. It runs in CI's GUI timing job.

### 4.4 The chooser for colour fields

`ColourChooser.tsx` is the editor's colour area, slider, model panel and alpha, without the swatch controls (03 §6.1).
Every colour field uses it: preferences colours, onion-skin colours, scene background, element marker colours, the
bone colour. It opens as a popover of the field. It holds a draft and sends the field's own command once, at OK or
when it closes. It previews nothing in the document; the field shows the draft.

As built (C7.1b step 3d):
- The editor's controls are one component, `ColourPickers`, shared by the editor and the chooser.
- The chooser is a chip, `<field>.chooser` or the field itself. It hands its field one colour: at OK, or at a close by
  a press outside, when the draft differs. Cancel and Escape hand nothing, and Escape closes only the chooser, not a
  dialog around it. The modal key path decides that (`modalFocus.ts`, `usePopoverEscape`; ruling G-25 item 2): the
  newest popover of the top modal takes Escape before the modal does, wherever the focus is, and the focus goes back to
  the chip.
- Staged fields keep their text and get the chip beside it; the chooser fills the text, and the dialog's OK sends it.
  These are the preference colours (the onion-skin tints and the element marker defaults among them), Element Colours,
  and the Marker and Background Colour dialogs.
- The bone colour sends at once: the chooser replaces the operating system's colour input under the same id and sends
  one `anim.skeleton.set` (ruling F-132 item 3 still holds; its three tests now drive the chooser).
- A field without alpha shows no Alpha and gets `#RRGGBB`.
- **Where it opens** (ruling G-28 item 4 (d); `chooserPlacement.ts`): under its chip, else above it, else beside neither,
  always wholly inside the window; taller than the window, it scrolls in itself. It is 280 wide, and never wider than
  the window less its gap of 4 on each side (ruling G-34 item 5: a floating panel may be 160 wide). Under 240 its
  components stand in one column; what still does not fit is scrolled to. It is drawn on the page, not inside the
  field's box, so no dialog, dock or scrolled list cuts it.
- The scene background has no field in the window yet. Its command, `storyline.scene.set`, is the storyline view's,
  and its field takes the chooser when that view is built.

### 4.5 Texture properties

`TextureProperties.tsx` (03 §6.6) is a dialog with: Name; Width and Height (read-only); Tile; Deformable by bones; the
preview thumbnail; Replace image (a file choice); OK and Cancel. OK sends one `colour.swatch.set` ("Edit Texture") with
every changed field. It has no live preview. 03 asks for none, and Tile applies only to zones painted afterwards.

As built (C7.1b step 3e; built on the proposal, not a stop):
- The properties are what the editor's window shows when its swatch is a texture. Edit Colour and a double-click open
  the editor for any swatch (`colour.editor.open`), so a person and an agent take one path, and 03 §5.3's "texture
  properties for a texture swatch" holds.
- OK sends the changed fields only, then closes the editor with `commit: false`. With nothing changed, OK only closes.
- A refusal of OK, such as `colour.imageLoadFailed`, stays on the form with its message. A refusal when the editor
  closes another way or moves to another swatch drops the form, and the main window says so with the swatch's name and
  the kernel's message (ruling G-34 item 3; section 4.2). A draft dropped at that moment because of a change elsewhere
  is told there too.
- The title bar's close, an agent's `colour.editor.close {commit: true}` and selecting another swatch commit the form's
  changes in one step, as they do a colour's edit (03 lines 477 and 488). The first build dropped them.
- A change elsewhere follows condition 3 of section 4.2 (ruling G-34 item 2). When a field the draft touches was changed
  elsewhere, the whole draft is dropped with the editor's line; a chosen replacement touches the image. A change of
  another field is shown and the draft kept. The form reads the swatch once more before it sends, so a change whose
  event is still on its way is not written over. The first build kept the draft always and wrote over the change.
- Replace image uses Add Texture's file choice and its remembered folder (`chooseImage`). The new image is named on the
  form and applied at OK.

## 5. The tint dialogs (`TintDialog.tsx`, 03 §4.5, §4.6)

- Opened by `colour.tintDialog.open {mode}` (UI state and the `shell.tintDialog` notice).
- **Controls:** the mode (RGB / HSB); the offsets, or the blend colour and alpha; Blending. Each is a slider kept in step
  with a `NumericField`; typed values are clamped.
- **The preview:** each change sends the command with `dryRun: true`. The answer's before and after values are applied
  as substitutions (§4.2) for every changed swatch of the target style, through the same relay. Offsets apply to the
  values the style had when the dialog opened, so a dry run against the document (unchanged until OK) is exact
  (03 §4.5).
- **OK** sends the command once (one step, "Offset Style" or "Blend Style") and relays `null`. **Cancel** relays `null`.
- **Condition 3** holds here too: a change to the target style or palette while the dialog is open drops the preview
  and re-runs the dry run on the new values.
- The budget: Tint on 1,000 swatches previews in 3.3 ms p95 and commits in 45.8 ms on the efficiency cores (C7.1a
  handoff §6).
- As built (C7.1b step 3f):
  - The main window opens the dialog on `shell.tintDialog {open: true, mode, paletteId, styleId}`, one at a time, and
    closes it on `{open: false}` (the kernel's notice when its palette or style goes).
  - The dry run is the command's own `dryRun` parameter. A dialog asks for its starting settings at open. For Tint
    Blend that is 50% black, so its preview starts at once.
  - While a dry run is in flight only the newest change is asked next, and an answer superseded meanwhile is not drawn.
  - A swatch that the newest answer no longer changes is relayed `null`.
  - OK and Cancel clear every preview. So does a dialog that goes some other way, which clears them on unmount.
  - Tint Blend's colour uses the shared pickers (`ColourPickers`): its RGB and HSV fields are shown together, so there
    is no separate mode switch. The chip shows the blend colour.
  - The dialog renders outside the window's actions, so its submit is the main window's typed submit, passed in.

As built (step 6): the dialog's preview hook is one object for the dialog's life (it was rebuilt each render, so every re-render asked a dry run, OK's included), and while OK is out a change event asks no dry run on the committed values.

## 6. The Edit Texture tool in the views (the window's account of design note 2 §3 and §4)

- **Handles** are drawn from the scene answer's `fillMapping` (form 1.10): the linear, radial and texture sets. They
  are drawn as an overlay by `canvas/overlayBuilder.ts`, at the view's scale, with no geometry of the window's own.
- **A drag:**
  - the press goes to `fill_press` (the grab and the handle);
  - each move goes to `fill_preview`, whose matrix the canvas draws as the held mapping (the preview is the release's
    dry run: one state, one answer);
  - the release goes through `pointer_in_window_grab`, which sends the release's commands;
  - a refusal (`gesture.targetChanged`, a locked drawing) shows the refusal line and draws the committed mapping.
- **The context menu** while the tool is active: Copy Fill Mapping (`colour.fillMapping.get {toClipboard: true}`) and
  Paste Fill Mapping (`colour.fillMapping.set {mapping: "clipboard"}` on the selected objects).
- **Validation:** rule R29 (`docs/canvas-format.md` §20.3) in `parseSceneAnswer`, and the form-1.10 golden corpus.
- **Three-way window rows** (D-32, E-85): every handle of design note 2's table through the real window, its states
  equal to the headless replay and to the direct command (the kernel legs are `c71_gesture::three_way`).
- **As built (step 5).** Three changes from the text above (where the manipulator lives, Paste's target, the items'
  reason), each built on the proposal, not a stop:
  - The manipulator lives in `canvas/fillMapping.ts` (`fillOverlay`), not `overlayBuilder.ts`. It is added to the
    selection's triangles in `CanvasView.tsx`, as the Perspective tool's box is. Its handles are the kernel's own unit
    points (a Vitest reads `CORNERS` and `SIDES` from `fill_gesture.rs`), mapped through the answer's matrix. During a
    drag it is drawn through the last `fill_preview` matrix. The release asks once more at its own point. That matrix is
    held until the committed answer draws (D-53), so the held manipulator is the released one (tested on the
    triangles).
  - Paste Fill Mapping applies to the manipulated object, the one the scene answer names. With this tool the selection
    is that object (03 §8.7).
  - With nothing manipulated, both items are disabled with the window's reason (`NO_FILL_TARGET`). This uses a new
    `unavailable` member of a menu item: the item keeps its command for parity and is never asked of the kernel. The
    reason is needed because a reference with a missing parameter would be completed by a dialog, not refused.
  - The tool acts in the Drawing view and in a Camera view running the drawing tools.
  - The press goes to `fill_press` and the commit carries its grab id. A press with no grab is a plain
    `pointer_in_window` commit, which selects.
  - R29 is in `scene.ts` (`fillMappingOf`). The form-1.10 corpus is
    `testdata/scene/valid/drawing-1.10-{linear,radial,texture}.json`. These files are written by the kernel
    (`c71_gesture::corpus`, `TT_UPDATE_GOLDEN=1`) and kept equal to its answers in kind, matrix, lock and members.
  - Each test has a control that fails: R29's form check removed, the held matrix ignored, the lock colour ignored,
    the texture handles reordered, a corpus matrix changed, the items without their reason, the reason asked of the
    kernel.

### 6.1 The fills the views draw (ruling G-28 item 3)

**What was missing.** The views drew a texture fill in its image's mean colour (SI-137, "until bitmap pixels are
transported"). Design note 1 §6.1 gives the textures to the canvas's GPU cache and leaves the bound to this note, ruling
G-7 (a) says how a too large one is drawn, and 06's rule of one reference picture asks for a stated tolerance. C7.1b's
first build had none of it and its handoff did not say so. A held texture mapping could show nothing, so this section
comes with the held fill.

**Texture records.** TTRD 1.1 makes a texture fill a gradient record of one colour, the image's mean, whose reserved
field names the image (`docs/canvas-format.md` §4.5); its other fields carry the tile flag, the image's size and the
drawing-to-unit matrix. A reader of 1.0 draws what 1.0 drew. (A record kind of its own was written first and dropped: the
version rule lets a minor version add no kind, and a 1.0 reader refuses one.) A bitmap node stays kind 3 and a skin's
texture fill stays a solid mesh, both in the mean colour; their pixels are not this milestone's (SI-137).

**Pixels.** `canvas_image {image, maxSide}` answers an image's size and its RGBA rows, premultiplied, off the document
thread. `maxSide` is the least of the device's largest texture side, `display.bitmapPreviewMaxSize` when it is set, and
what the cache has left. A larger image is reduced by an area average (premultiplied).

**The cache.** Each canvas back end keeps one GPU texture per image that a resident drawing uses, and drops it with the
last of them. The bound is 256 MiB a view (as corrected by ruling G-34 item 4):
- It counts what the device holds, an old texture until its replacement is in included, plus what is asked for. The
  first build counted the side it last asked for, so replacing held images could pass the bound.
- The images in use share three quarters of it. While their sizes come to more, the largest is halved in side (the last
  used among equals), so the bound takes detail and never the picture. The first build gave all of it to the first
  images and left a later one a flat colour, also when the others had gone.
- The last quarter is the room in which an image is replaced while its old texture is still drawn. An image that gets
  smaller is asked for first. The cost: four images of 4,096 by 4,096 are drawn as two at that side and two at half of
  it, where the whole bound would have held all four; with all four held there would be no room to replace one, so each
  change would show an image's mean colour for a moment.
- A change of the images in use, or of `display.bitmapPreviewMaxSize`, shares it again, so detail comes back when room
  does.
- A failed load keeps the texture the image has, and its count. The next upload of a drawing that uses the image asks
  again.
While an image's first answer is on its way, or was a refusal, its meshes draw in the mean colour.

**Sampling.** As the final renderer samples: premultiplied, linear between texel centres (nearest with
`display.smoothBitmaps` off), repeated with Tile on; with Tile off the unit square alone is covered, its edge
antialiased over one pixel.

**Tolerance.** On both back ends, for an image drawn at its full size: each channel within 6 of 255 of the final
renderer's picture away from edges (one pixel), as for gradients. A reduced image has no pixel tolerance: its texels are
averages of the full image's.

**The held mapping.** Each gradient and texture record carries the tag of its object, 15 bits of a hash of the object's id
(format §4.6). While a drag is held, the records of the drawing in `fillMapping`, at the revision shown at the press,
whose tag is `fillMapping.objectId`'s are drawn through `inverse(H) · M · D`: `H` the matrix `fill_preview` answered, `M`
the one the scene answer gives, `D` the record's own. Every other record keeps its own.
- It is held until the committed answer draws, as the handles are: a payload of another revision draws its own matrices,
  so no frame shows both or neither. The release asks once more at its own point, so the held picture is the released
  one.
- A skin in a Camera view draws in its skeleton's space. Its `D` starts there, and `inverse(H) · M` is applied after it,
  so one formula serves both. (The first design named the record by its number, which a skin, whose fills are cut on a
  grid into several records, could not use.)
- Two objects of one drawing share a tag once in 32,767 pairs; both then follow the drag, and the release is right.

**Judged on pixels** (`scripts/c71b-fill-hold.py`, OS form, both back ends): a linear, a radial, a tiled and an untiled
texture fill, each dragged by a handle and held. The held picture equals the released one within 2 of 255 everywhere in
the view, and both differ from the picture before. The control draws the old build's rule (the handles alone move) and
must fail.

## 7. Rows, tests and budgets

- **The 36 deferred entries owned by "M7 C7.1"** are bound, each with a D-39 row in both forms (OS and MCP). `deferred.json`
  keeps none owned by C7.1.
- **D-44 flows:** Delete Palette (Cancel default, OK); the export overwrite question (No returns, Yes writes); the
  import's busy line; the name prompts' refusals; texture properties OK and Cancel; the tint dialogs' OK and
  Cancel; the editor's OK, Cancel and close.
- **The colour gui job** (G-4) carries the colour share of the GUI rows on both systems; a green run is 44 of 44 from
  the push that adds it.
- **Vitest:** the store slices and their re-reads; the chips; the virtualised list; G-5's conditions 2 to 4; the
  gradient bar's gestures; the chooser's single send; the tint preview's exactness against the commit; R29.
- **Picture judgements** (F-135, F-138): the editor's preview against the committed render judges filled zones,
  strokes and a translucent swatch, with a control case that must fail.
- **Budgets** (plan §6, pinned both ways): the editor's drag move to a drawn frame (16.7 ms p95) on a drawing using the
  swatch in 2,000 zones; a swatch commit to frame (50 ms p95, sample scene); an Edit Texture drag move (16.7 ms p95);
  G-6's figures for a 10,000-swatch palette.
- **Manual checks** (plan §9): the colour area's feel, the chips' checker at high DPI, and the editor window's place
  across two screens.

## 8. Order of work

1. §2's two kernel additions, with tests.
2. The store slices and the panel (§3), and its rows.
3. The preview substitution and the relay (§4.2), then the editor (§4.3), the chooser (§4.4) and texture properties
   (§4.5).
4. The tint dialogs (§5).
5. The Edit Texture handles and menu (§6).
6. The colour gui job, the budgets, and the OS-form run of every row before the handoff.
