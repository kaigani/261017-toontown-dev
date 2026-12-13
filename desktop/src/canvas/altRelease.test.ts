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
});
