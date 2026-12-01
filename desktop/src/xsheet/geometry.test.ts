// The window's Exposure Sheet geometry against the kernel's (reviews/M5-design-xsheet-view.md section 3): the shared
// case table, and the two JSON files byte-equal to the kernel's originals.
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import cases from './xsheet-geometry-cases.json';
import { columnAt, dropIndex, frameAt, rowHeight, sheetWindow } from './geometry';

const here = path.dirname(fileURLToPath(import.meta.url));
const crate = (name: string) =>
  readFileSync(path.join(here, '..', '..', '..', 'crates', 'executor', 'src', name), 'utf8');
const local = (name: string) => readFileSync(path.join(here, name), 'utf8');

describe('the Exposure Sheet geometry', () => {
  it("keeps byte copies of the kernel's layout and case table", () => {
    for (const name of ['xsheet-layout.json', 'xsheet-geometry-cases.json']) {
      expect(local(name), name).toBe(crate(name));
    }
  });

  it('maps y to the frame as the kernel does, with and without thumbnails', () => {
    expect(cases.frameAt.length).toBeGreaterThan(50);
    for (const c of cases.frameAt) {
      expect(frameAt(c.thumbnails, c.scrollTop, c.y), JSON.stringify(c)).toBe(c.frame);
    }
  });

  it('maps x to the column as the kernel does, with unequal widths and a scroll', () => {
    expect(cases.columnAt.length).toBeGreaterThan(100);
    for (const c of cases.columnAt) {
      expect(columnAt(c.widths, c.scrollLeft, c.x), JSON.stringify(c)).toBe(c.column);
    }
  });

  it("finds a header drag's drop index as the kernel does", () => {
    for (const c of cases.dropIndex) {
      expect(dropIndex(c.widths, c.scrollLeft, c.x), JSON.stringify(c)).toBe(c.index);
    }
  });

  it('draws the rows and columns in view with a margin, never past the ends', () => {
    const widths = [80, 80, 120, 80, 80, 80];
    const w = sheetWindow(
      { width: 200, height: 10 * rowHeight(false), scrollTop: 0, scrollLeft: 0 },
      widths,
      false,
      2,
    );
    expect(w.from).toBe(1);
    expect(w.to).toBe(12);
    expect(w.firstColumn).toBe(0);
    expect(w.lastColumn).toBe(4);
    const scrolled = sheetWindow(
      { width: 100, height: 3 * rowHeight(true), scrollTop: 50 * rowHeight(true), scrollLeft: 300 },
      widths,
      true,
      1,
    );
    expect(scrolled.from).toBe(50);
    expect(scrolled.to).toBe(54);
    expect(scrolled.firstColumn).toBe(2);
    expect(scrolled.lastColumn).toBe(5);
    const none = sheetWindow({ width: 100, height: 100, scrollTop: 0, scrollLeft: 0 }, [], false, 3);
    expect(none.lastColumn).toBeLessThan(none.firstColumn);
  });
});
