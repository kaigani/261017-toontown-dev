// Alt held through a canvas gesture (ruling F-113, SI-246; design note 13 §2): its release is consumed, so Windows'
// native menu bar does not wake and the next key reaches the view; Alt alone is left to the menu.
import { describe, expect, it } from 'vitest';

import { altGuard } from './altRelease';

const key = (k: string) => {
  const e = { key: k, prevented: false, preventDefault: () => (e.prevented = true) };
  return e;
};

describe('the Alt release after a gesture (F-113)', () => {
  it("consumes Alt's release after a press or a move with Alt held, once", () => {
    const g = altGuard();
    g.pointer({ altKey: true });
    const up = key('Alt');
    expect(g.keyUp(up)).toBe(true);
    expect(up.prevented).toBe(true);
    // The next Alt alone wakes the menu as usual.
    const again = key('Alt');
    expect(g.keyUp(again)).toBe(false);
    expect(again.prevented).toBe(false);
  });

  it('leaves Alt alone without a gesture, and other keys always', () => {
    const g = altGuard();
    g.pointer({ altKey: false });
    const up = key('Alt');
    expect(g.keyUp(up)).toBe(false);
    expect(up.prevented).toBe(false);
    g.pointer({ altKey: true });
    const other = key('b');
    expect(g.keyUp(other)).toBe(false);
    expect(other.prevented).toBe(false);
    // Still armed for Alt's own release.
    expect(g.keyUp(key('Alt'))).toBe(true);
  });

  // Ruling F-130 item 4 (C63B-R1S-04): a release the view does not see never consumes a later Alt.
  it('disarms when focus leaves the window with Alt down', () => {
    const g = altGuard();
    g.pointer({ altKey: true });
    g.disarm();
    const up = key('Alt');
    expect(g.keyUp(up)).toBe(false);
    expect(up.prevented).toBe(false);
  });

  it('disarms at a pointer event without Alt, and at a fresh Alt press (not a repeat)', () => {
    const g = altGuard();
    g.pointer({ altKey: true });
    g.pointer({ altKey: false }, false);
    expect(g.keyUp(key('Alt'))).toBe(false);
    g.pointer({ altKey: true });
    g.keyDown({ key: 'Alt', repeat: true });
    expect(g.keyUp(key('Alt'))).toBe(true);
    g.pointer({ altKey: true });
    g.keyDown({ key: 'Alt', repeat: false });
    expect(g.keyUp(key('Alt'))).toBe(false);
    // Other keys leave it armed.
    g.pointer({ altKey: true });
    g.keyDown({ key: 'b' });
    expect(g.keyUp(key('Alt'))).toBe(true);
  });

  it('a hover with Alt held arms nothing; only a press or a pressed move does', () => {
    const g = altGuard();
    g.pointer({ altKey: true }, false);
    expect(g.keyUp(key('Alt'))).toBe(false);
    g.pointer({ altKey: true }, true);
    expect(g.keyUp(key('Alt'))).toBe(true);
  });

  it("AltGr's release is never consumed and disarms the guard", () => {
    const g = altGuard();
    g.pointer({ altKey: true });
    const gr = key('AltGraph');
    expect(g.keyUp(gr)).toBe(false);
    expect(gr.prevented).toBe(false);
    expect(g.keyUp(key('Alt'))).toBe(false);
  });
});
