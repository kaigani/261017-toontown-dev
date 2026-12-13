// Alt held through a canvas gesture (ruling F-113, SI-246; design note 13 §2). On Windows, Alt pressed and released with
// no other key between wakes the native menu bar on the release, and the next key goes to the menu. Alt is the views'
// alternate modifier (the Bone creator's new chain, SI-237's add-key click), so after a pointer gesture with Alt held
// its release is consumed: the menu bar stays asleep and the next key reaches the view. Alt pressed and released
// without a gesture still wakes the menu, as everywhere else.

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
  /** A press, or a move while pressed, in the view: Alt held through it arms the guard. */
  pointer(e: AltPointer): void;
  /** A key-up: Alt's, when armed, is consumed (true), and the guard disarms. */
  keyUp(e: AltKey): boolean;
}

export function altGuard(): AltGuard {
  let armed = false;
  return {
    pointer(e) {
      if (e.altKey) armed = true;
    },
    keyUp(e) {
      if (e.key !== 'Alt') return false;
      const consumed = armed;
      armed = false;
      if (consumed) e.preventDefault();
      return consumed;
    },
  };
}
