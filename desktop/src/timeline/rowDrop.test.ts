// @vitest-environment node
// Ruling F-130 item 7: the layer list's no-drop rule, the kernel's `row_drop` refusals (timing_gesture.rs): a bone row
// dropped onto its own descendant does nothing, and the list says so while the pointer is there.
import { describe, expect, it } from 'vitest';

import type { TimelineRow } from './model';
import { rowDropRefused } from './rowDrop';

const H = 24;
const ZONE = 0.25;

function row(elementId: string, type: string, parentId: string | null): TimelineRow {
  return {
    elementId,
    name: elementId,
    type,
    depth: 0,
    parentId,
    collapsed: false,
    visibleInScene: true,
    hiddenByParent: false,
    locked: false,
    bar: null,
    keyframes: [],
    childKeyframeFrames: [],
  };
}

// Skeleton S > bone group G > Arm > Hand > Finger; a drawing D at the top level.
const rows = [
  row('S', 'skeleton', null),
  row('G', 'peg', 'S'),
  row('Arm', 'bone', 'G'),
  row('Hand', 'bone', 'Arm'),
  row('Finger', 'bone', 'Hand'),
  row('D', 'drawing', null),
];
const at = (i: number, frac: number) => (i + frac) * H;
const none = new Set<string>();

describe('the layer list’s no-drop rule (F-130 item 7)', () => {
  it('a bone dropped onto itself or its own descendant does nothing', () => {
    expect(rowDropRefused(rows, 2, none, at(3, 0.5), H, ZONE)).toBe(true); // Arm onto Hand
    expect(rowDropRefused(rows, 2, none, at(4, 0.5), H, ZONE)).toBe(true); // Arm onto Finger
    expect(rowDropRefused(rows, 2, none, at(2, 0.5), H, ZONE)).toBe(true); // Arm onto itself
  });

  it('between rows of a level inside the moving set does nothing; elsewhere it moves', () => {
    expect(rowDropRefused(rows, 2, none, at(4, 0.1), H, ZONE)).toBe(true); // above Finger: Hand's level
    expect(rowDropRefused(rows, 2, none, at(3, 0.9), H, ZONE)).toBe(true); // below Hand (expanded): Hand's level
    expect(rowDropRefused(rows, 2, none, at(5, 0.1), H, ZONE)).toBe(false); // above D: the top level
    expect(rowDropRefused(rows, 2, none, at(9, 0.5), H, ZONE)).toBe(false); // below the last row
  });

  it("onto the moving rows' own parent does nothing; onto another parent it moves", () => {
    expect(rowDropRefused(rows, 3, none, at(2, 0.5), H, ZONE)).toBe(true); // Hand onto Arm, its parent
    expect(rowDropRefused(rows, 4, none, at(2, 0.5), H, ZONE)).toBe(false); // Finger onto Arm
  });

  it('a press on a selected row moves the selection: the rule follows every selected row', () => {
    const sel = new Set(['Hand', 'D']);
    expect(rowDropRefused(rows, 5, sel, at(4, 0.5), H, ZONE)).toBe(true); // onto Finger, under Hand
    expect(rowDropRefused(rows, 5, none, at(4, 0.5), H, ZONE)).toBe(false); // D alone: onto Finger moves it
  });
});
