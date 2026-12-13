// Alt held through a canvas gesture (ruling F-113, SI-246; design note 13 §2). On Windows, Alt pressed and released with
// no other key between wakes the native menu bar on the release, and the next key goes to the menu. Alt is the views'
// alternate modifier (the Bone creator's new chain, SI-237's add-key click), so after a pointer gesture with Alt held
// its release is consumed: the menu bar stays asleep and the next key reaches the view. Alt pressed and released
// without a gesture still wakes the menu, as everywhere else.
//
// A release the view does not see (ruling F-130 item 4, C63B-R1S-04: focus left the window with Alt down) must not
// consume a later Alt: the guard disarms when the window loses focus, at a pointer event without Alt (Alt is not held,
// so its release went unseen), and at a fresh Alt press (not a repeat: the earlier release went unseen).
//
// AltGr (Windows: Ctrl+Alt, the key `AltGraph`): its pointer events carry `altKey`, so it is the alternate modifier as
// Alt is; its key-up is `AltGraph`, never consumed (Windows wakes no menu bar for Ctrl+Alt), and it disarms the guard.

/** What the guard reads of a pointer event. */
export interface AltPointer {
  readonly altKey: boolean;
}

/** What the guard reads of, and does to, a key event. */
export interface AltKey {
  readonly key: string;
  preventDefault(): void;
}

export interface AltGuard {
  /** A pointer event in the view: Alt held through a press or a move while pressed (`pressed`) arms the guard; any
   *  pointer event without Alt disarms it. */
  pointer(e: AltPointer, pressed?: boolean): void;
  /** A key-down: a fresh Alt (not a repeat) disarms the guard. */
  keyDown(e: { readonly key: string; readonly repeat?: boolean }): void;
  /** A key-up: Alt's, when armed, is consumed (true), and the guard disarms; AltGr's disarms it. */
  keyUp(e: AltKey): boolean;
  /** Focus left the window: a release there is not seen. */
  disarm(): void;
}

export function altGuard(): AltGuard {
  let armed = false;
  return {
    pointer(e, pressed = true) {
      if (!e.altKey) armed = false;
      else if (pressed) armed = true;
    },
    keyDown(e) {
      if (e.key === 'Alt' && e.repeat !== true) armed = false;
    },
    disarm() {
      armed = false;
    },
    keyUp(e) {
      if (e.key === 'AltGraph') armed = false;
      if (e.key !== 'Alt') return false;
      const consumed = armed;
      armed = false;
      if (consumed) e.preventDefault();
      return consumed;
    },
  };
}
