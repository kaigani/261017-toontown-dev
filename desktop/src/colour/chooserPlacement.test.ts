// Ruling G-28 item 4(d): the chooser is visible in full wherever its chip is, at the window sizes a scaled screen gives.
import { describe, expect, it } from 'vitest';

import { placeChooser } from './chooserPlacement';

const SIZE = { width: 280, height: 420 };
const chip = (left: number, top: number) => ({ left, top, bottom: top + 18 });

describe('placeChooser', () => {
  it('opens under the chip where there is room, above it otherwise', () => {
    expect(placeChooser(chip(100, 50), SIZE, { width: 1280, height: 800 })).toEqual({
      left: 100,
      top: 72,
      maxHeight: null,
    });
    expect(placeChooser(chip(100, 600), SIZE, { width: 1280, height: 800 })).toEqual({
      left: 100,
      top: 176,
      maxHeight: null,
    });
  });

  it('is inside the window for every chip place, at 100 and 150 percent scaling', () => {
    for (const area of [
      { width: 1280, height: 800 },
      { width: 853, height: 533 },
    ]) {
      for (let x = -40; x <= area.width + 40; x += 37) {
        for (let y = -40; y <= area.height + 40; y += 29) {
          const p = placeChooser(chip(x, y), SIZE, area);
          expect(p.maxHeight).toBeNull();
          expect(p.left).toBeGreaterThanOrEqual(0);
          expect(p.top).toBeGreaterThanOrEqual(0);
          expect(p.left + SIZE.width).toBeLessThanOrEqual(area.width);
          expect(p.top + SIZE.height).toBeLessThanOrEqual(area.height);
        }
      }
    }
  });

  it('scrolls inside a window shorter than it', () => {
    expect(placeChooser(chip(10, 10), SIZE, { width: 400, height: 300 })).toEqual({
      left: 10,
      top: 4,
      maxHeight: 292,
    });
  });
});
