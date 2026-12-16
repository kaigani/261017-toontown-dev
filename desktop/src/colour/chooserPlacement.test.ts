// @vitest-environment node
// Ruling G-28 item 4(d): the chooser is visible in full wherever its chip is, at the window sizes a scaled screen gives.
import { describe, expect, it } from 'vitest';

import { readFileSync } from 'node:fs';

import { chooserRoom, placeChooser } from './chooserPlacement';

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

  it('is inside a narrow floating window for every chip place, as wide as its styles let it be (G-34 item 5)', () => {
    // The stylesheet's width is the one the placement counts on.
    const css = readFileSync(new URL('../styles.css', import.meta.url), 'utf8');
    const rule = /\.colour-chooser-popover \{([^}]*)\}/.exec(css)?.[1] ?? '';
    const width = Number(/\bwidth: (\d+)px/.exec(rule)?.[1]);
    expect(width).toBe(SIZE.width);
    expect(Number(/max-width: calc\(100vw - (\d+)px\)/.exec(rule)?.[1])).toBe(300 - chooserRoom(300));
    expect(rule).toContain('overflow: auto');
    for (const area of [
      { width: 260, height: 480 },
      { width: 160, height: 480 },
      { width: 160, height: 120 },
    ]) {
      const size = { width: Math.min(width, chooserRoom(area.width)), height: SIZE.height };
      for (let x = -20; x <= area.width + 20; x += 13) {
        for (let y = -20; y <= area.height + 20; y += 17) {
          const p = placeChooser(chip(x, y), size, area);
          expect(p.left).toBeGreaterThanOrEqual(0);
          expect(p.left + size.width).toBeLessThanOrEqual(area.width);
          expect(p.top + (p.maxHeight ?? size.height)).toBeLessThanOrEqual(area.height);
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
