# M8 C8.1b: the layout check with the sound panels

`python -I scripts/c71b-layout-check.py <diagnostics toontown.exe> <out>`, the diagnostics release build, on the Windows
workstation, 2026-12-30. CI runs the same script in the `timing gui` job.

C8.1b adds the following rows, each at 100 and at 150 percent:

- **Properties, a sound element, docked and at 160 wide.** The sound page: the name, Import…, Edit Sound and Lip-sync.
- **Sound element editor, docked.** A placement of the host's click track is selected, so every field, the transports
  and the properties line show. The track is written beside the report: the plan now names the report's folder, `dir`.

The rows are in `desktop/src/diagnostics/soundLayout.ts` and `propertiesLayout.ts`.

## Result

`layout-check.log` and `layout-manifest.json`: **326 rows, all ok**, in 163 s.

## Before the fix

The first run of the new rows is in `archive/before-the-row-fix/layout-check.log`. It failed in two ways.

- **"Scrubbing" was cut, under `soundEditor.zoom`**, at 100 and at 150 percent. That was a real defect. The editor's
  rows used the two-column `.field` grid, so the Zoom field ran out of its 120-pixel column over the Scrubbing check
  box's words. The editor's rows now stand in a wrapping row (`.sound-editor .field` in `styles.css`).
- **The particle rows at 100 percent waited for their type buttons.** The editor's panel was left showing in the dock,
  in front of Properties. The sound rows now run after the particle rows and hide the panel when they are done. In
  the same run the sound rows also measured the editor after closing it; they now measure first, then close.

M7's `timing gui` failures on macOS (the effect preview and ten presets at 150 percent, G-69 item 4, fixed on M7 by
`04135bb4`) do not appear in this Windows run.
