// @vitest-environment node
// An effect's row in the Timeline (06 §2.7; M7 design note 5 §4): when its icon is dimmed and what it says; the drop rule
// for a parameter row; the row's and the cell's menu items; the keyframe's shape.
import { describe, expect, it } from 'vitest';

import { PARENTABLE, type TimelineRow } from '../timeline/model';
import { cellMenu, rowMenu, type TimelineMenu } from '../timeline/menus';
import { rowDropRefused } from '../timeline/rowDrop';
import { whyInactive } from './effectRow';

const row = (
  elementId: string,
  type: string,
  parentId: string | null = null,
  more: Partial<TimelineRow> = {},
): TimelineRow => ({
  elementId,
  name: elementId,
  type,
  depth: 0,
  parentId,
  collapsed: false,
  visibleInScene: true,
  hiddenByParent: false,
  locked: false,
  bar: { start: 3, end: 10, loops: 1 },
  keyframes: [],
  childKeyframeFrames: [],
  ...more,
});

describe('why an effect does nothing at a frame', () => {
  const clip = row('C', 'clipping');
  const mask = row('M', 'effectParameter', 'C');
  it('acts inside its span, both ends included', () => {
    for (const f of [3, 7, 10]) expect(whyInactive(clip, [clip, mask], f, true)).toBeNull();
    for (const f of [2, 11]) expect(whyInactive(clip, [clip, mask], f, true)).toMatch(/not at this frame/);
  });
  it('the switch of all effects, a hidden effect, a hidden parent, a hidden mask', () => {
    expect(whyInactive(clip, [clip, mask], 5, false)).toMatch(/Effects in Views/);
    expect(whyInactive({ ...clip, visibleInScene: false }, [], 5, true)).toMatch(/hidden/);
    expect(whyInactive({ ...clip, hiddenByParent: true }, [], 5, true)).toMatch(/hidden/);
    expect(whyInactive(clip, [clip, { ...mask, visibleInScene: false }], 5, true)).toMatch(/parameter row/);
    // Another effect's hidden mask is not this one's.
    const other = row('N', 'effectParameter', 'D', { visibleInScene: false });
    expect(whyInactive(clip, [clip, mask, other], 5, true)).toBeNull();
  });
});

describe('a drop on a parameter row', () => {
  const rows = [
    row('C', 'clipping'),
    row('M', 'effectParameter', 'C'),
    row('In', 'drawing', 'M'),
    row('Pic', 'image'),
    row('Snd', 'sound'),
    row('Cam', 'camera'),
  ];
  const at = (i: number, frac: number) => (i + frac) * 20;
  const refused = (from: number, y: number) => rowDropRefused(rows, from, new Set(), y, 20, 0.25);
  it('what goes into a mask, and what does not, onto the row and between its rows', () => {
    expect(refused(3, at(1, 0.5))).toBe(false);
    expect(refused(4, at(1, 0.5))).toBe(true);
    expect(refused(5, at(1, 0.5))).toBe(true);
    expect(refused(3, at(2, 0.1))).toBe(false);
    expect(refused(4, at(2, 0.1))).toBe(true);
  });
  it('a misfit still goes onto the effect itself, and an element out of the mask to the top level', () => {
    expect(refused(4, at(0, 0.5))).toBe(false);
    expect(refused(2, at(0, 0.1))).toBe(false);
  });
  it('every effect type can be a parent', () => {
    for (const t of ['clipping', 'blur', 'particleNature', 'effectParameter'])
      expect(PARENTABLE.has(t)).toBe(true);
    expect(PARENTABLE.has('drawing')).toBe(false);
  });
});

describe('the menus of an effect row', () => {
  const item = (m: TimelineMenu, id: string) => m.groups.flatMap((g) => g.items).find((i) => i.id === id);
  it('an animatable effect has its own keyframe commands and the function editor', () => {
    const blur = row('B', 'blur');
    const m = rowMenu(blur, [blur], [], 6);
    expect(item(m, 'timeline.row.addEffectKey')).toMatchObject({
      command: 'fx.keyframe.add',
      params: { effectId: 'B', frame: 6 },
    });
    expect(item(m, 'timeline.row.removeEffectKey')).toMatchObject({ command: 'fx.keyframe.remove' });
    expect(item(m, 'timeline.row.functionEditor')).toMatchObject({
      params: { nodeId: 'B', channel: 'radius' },
    });
    expect(item(cellMenu(blur, 4), 'timeline.cell.addKey')).toMatchObject({
      command: 'fx.keyframe.add',
      params: { effectId: 'B', frame: 4 },
    });
  });
  it('a clipping and a shadow have no keyframes, and a peg keeps its own', () => {
    for (const r of [row('C', 'clipping'), row('D', 'dropShadow')])
      expect(item(rowMenu(r, [r], []), 'timeline.row.addEffectKey')).toBeUndefined();
    const peg = row('P', 'peg');
    expect(item(rowMenu(peg, [peg], []), 'timeline.row.addEffectKey')).toBeUndefined();
    expect(item(cellMenu(peg, 4), 'timeline.cell.addKey')).toMatchObject({ command: 'anim.key.add' });
  });
});
