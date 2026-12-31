# M8 design note 7: the Sound tools palette (C8.1b; not gated)

Sources: 01 line 325 and line 363 (the tool palettes, `soundTools`), 07 line 156 (Import Sound "from the sound
toolbar"), 07 line 369 (the sound element editor "from the sound toolbar"), 07 line 623 (the Lip-sync panel "from the
sound toolbar"), 07 §8 and spec A lines 722 and 726 (the two sound switches).

## 1. What it holds

01 names the palette and 07 names three things reached from it; no section lists its contents. The palette holds, in
this order, commands rather than tools (as the Effect tools palette, M7 design note 5 §3: nothing stays pressed but
the switches):

| Button | Command | Parameters | Until it works |
|---|---|---|---|
| Import Sound… | `sound.import` | `{sceneId}` of the current scene, so the kernel makes a new element (07 §3 and §4.1: "Import sound as new element"; without it the import fills the current sound element); the window's file chooser fills `path` (07 §2.1: the sound formats, then all files), as for the Timeline row menu's Import Sound | works since C8.1a (C8.1b: the chooser, and `sceneId`) |
| Edit Sound | `sound.editor.open` | `{elementId}` of the current element | disabled with the kernel's reason when the current element is not a sound element (07 line 370) |
| Lip-sync | `lipsync.panel.open` | `{soundElementId}` when the current element is a sound element, else `{}` | C8.2b: disabled with the kernel's reason until then |
| Sound Playback | `sound.playback.set` | `{}`, completed by the kernel to the next state (O-10) | works |
| Sound Scrubbing | `sound.scrubbing.set` | `{}`, completed likewise | works |

The two switches are not named for the toolbar by 07; they are the per-user sound switches 07 §8 gives the Play menu
and the Timeline ruler, and are added here because a palette is where 01 §5.2 puts a tool family's quick controls.
Built on this proposal, not a stop (F-69); a reviewer may strike them (two buttons, no command change).

## 2. Window

- `desktop/src/sound/SoundToolButtons.tsx`, rendered by `ToolPaletteRail` for `soundTools` as the other palettes.
- Availability from the kernel (`useAvailability`), `aria-pressed` from `checked` for the switches; the switches
  refresh through `shell.playbackOptions` (C8.1b, `fffdf371`), which the store already listens to.
- Catalogue and `help.rs`: `soundTools` loses its owner.

## 3. Tests and rows

- Vitest: each button's command and parameters, the disabled reasons, the switches' pressed state following the
  kernel.
- Parity: the palette shown in the main window surface (as `effectTools`).
- D-39: Edit Sound and the two switches take the C8.1b reason until their window rows run; Import Sound and Lip-sync
  take the registered-not-implemented reason.
