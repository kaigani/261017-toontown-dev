// A recording's held press (05 line 1056: "During a recording other scene interaction is blocked"; ruling F-90): while
// the Record tool's press is held in a scene view, the window's key bindings do not run, so no key changes the
// document, the selection, the tool or the current frame under the recording. Escape stays the canvas's own: it cancels
// the recording and commits nothing. The pointer is the canvas's capture; an agent's change waits under D-12.

let held = false;

/** The canvas notes a recording press held (true from its answer while the button is down; false at the release, a
 *  cancel or a lost capture). */
export function setRecordingHeld(on: boolean): void {
  held = on;
}

/** Whether a recording's press is held now. */
export function recordingHeld(): boolean {
  return held;
}
