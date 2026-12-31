// The Timeline's context menus (reviews/M5-design-timeline-view.md section 5): every item's parameters are valid
// against its command's generated schema, ids are unique, and the items follow the clicked row's type.
import { describe, expect, it } from 'vitest';

import { paramProblems } from '../ipc';
import { NO_CURVE } from '../effects/particleModel';
import { cellMenu, rowMenu, rulerMenu, type TimelineMenu } from './menus';
import type { TimelineRow } from './model';

function row(type: string, over: Partial<TimelineRow> = {}): TimelineRow {
  return {
    elementId: `el_${type}`,
    name: type,
    type,
    depth: 0,
    parentId: null,
    collapsed: false,
    visibleInScene: true,
    hiddenByParent: false,
    locked: false,
    bar: { start: 1, end: 24, loops: 1 },
    keyframes: [],
    childKeyframeFrames: [],
    ...over,
  };
}

const TYPES = ['drawing', 'annotation', 'peg', 'camera', 'clipping', 'skeleton', 'sound', 'blur'];
const SNOW = row('particleNature', {
  blocks: [
    { blockId: 'b1', start: 1, end: 24, type: 'snow' },
    { blockId: 'b2', start: 25, end: 48, type: 'rain' },
  ],
});

function everyMenu(): [string, TimelineMenu][] {
  const rows = [...TYPES.map((t) => row(t)), SNOW];
  const out: [string, TimelineMenu][] = [];
  for (const r of rows) {
    out.push([`row ${r.type}`, rowMenu(r, rows, [])]);
    out.push([`row ${r.type} selected`, rowMenu(r, rows, [r.elementId, 'el_other'])]);
    out.push([`cell ${r.type}`, cellMenu(r, 12)]);
  }
  out.push(['ruler', rulerMenu(7)]);
  return out;
}

describe('the Timeline context menus', () => {
  it("give every item parameters its command's schema accepts", () => {
    for (const [name, menu] of everyMenu()) {
      for (const g of menu.groups) {
        for (const item of g.items) {
          // An owner-only item has no command yet (ruling E-47). A required member left out is completed by the kernel
          // (a toggle's next state) or by a dialog (01 §0); every member given must be valid.
          if (item.owner) continue;
          const problems = paramProblems(item.command, item.params ?? {}).filter(
            (p) => !/^\/[^/]+: required$/.test(p),
          );
          expect(problems, `${name}: ${item.id}`).toEqual([]);
        }
      }
    }
  });

  it('give every item a unique id within its menu', () => {
    for (const [name, menu] of everyMenu()) {
      const ids = [...menu.groups.flatMap((g) => g.items.map((i) => i.id)), ...menu.dialogs.map((d) => d.id)];
      expect(new Set(ids).size, name).toBe(ids.length);
    }
  });

  it('follow the row: extend children on pegs, annotation on drawings, loops when loopable', () => {
    const ids = (m: TimelineMenu) => [
      ...m.groups.flatMap((g) => g.items.map((i) => i.id)),
      ...m.dialogs.map((d) => d.id),
    ];
    expect(ids(cellMenu(row('peg'), 3))).toContain('timeline.cell.addKey');
    expect(ids(cellMenu(row('peg'), 3))).toContain('timeline.cell.extendChildren');
    // Ruling E-2 (b): the keyframe items on every row (the kernel refuses a row that cannot be keyed).
    expect(ids(cellMenu(row('drawing'), 3))).toContain('timeline.cell.addKey');
    expect(ids(rowMenu(row('drawing'), [], []))).toContain('timeline.row.annotation');
    expect(ids(rowMenu(row('peg'), [], []))).not.toContain('timeline.row.annotation');
    expect(ids(rowMenu(row('peg'), [], []))).toContain('timeline.row.changeLoops');
    expect(ids(rowMenu(row('camera'), [], []))).not.toContain('timeline.row.changeLoops');
    expect(ids(rowMenu(row('clipping'), [], []))).toContain('timeline.row.effectParameters');
  });

  it("a peg's or a camera's keys: Cut, Copy and Paste Keys over the selected span (design note 10 §7)", () => {
    const item = (m: TimelineMenu, id: string) => m.groups.flatMap((g) => g.items).find((i) => i.id === id);
    const peg = cellMenu(row('peg'), 5, { from: 3, to: 9 });
    expect(item(peg, 'timeline.cell.copyKeys')).toMatchObject({
      command: 'anim.channel.copy',
      params: {
        nodeId: 'el_peg',
        channels: ['position', 'velocity', 'pivot', 'rotation', 'scale', 'skew'],
        from: 3,
        to: 9,
      },
    });
    expect(item(peg, 'timeline.cell.cutKeys')).toMatchObject({
      command: 'anim.channel.cut',
      params: { nodeIds: ['el_peg'], from: 3, to: 9 },
    });
    expect(item(peg, 'timeline.cell.pasteKeys')).toMatchObject({
      command: 'anim.channel.paste',
      params: { nodeIds: ['el_peg'], frame: 5 },
    });
    // No selection: the clicked frame alone; a camera's channels.
    expect(item(cellMenu(row('camera'), 7), 'timeline.cell.copyKeys')).toMatchObject({
      params: { nodeId: 'el_camera', channels: ['position', 'velocity', 'rotation', 'fov'], from: 7, to: 7 },
    });
    // A row with exposure cells keeps the generic items alone.
    expect(item(cellMenu(row('drawing'), 5), 'timeline.cell.copyKeys')).toBeUndefined();
    expect(item(cellMenu(row('drawing'), 5), 'timeline.cell.copy')).toBeDefined();
  });

  it('act on the selected rows when the clicked row is one of them, else on the clicked row', () => {
    const r = row('peg');
    const del = (m: TimelineMenu) =>
      m.groups.flatMap((g) => g.items).find((i) => i.id === 'timeline.row.delete');
    expect(del(rowMenu(r, [r], ['el_a', 'el_peg']))?.params).toEqual({ elementIds: ['el_a', 'el_peg'] });
    expect(del(rowMenu(r, [r], ['el_a']))?.params).toEqual({ elementIds: ['el_peg'] });
  });

  it('delete bones and a skeleton with their own commands (design note 13 §7)', () => {
    const del = (m: TimelineMenu) =>
      m.groups.flatMap((g) => g.items).find((i) => i.id === 'timeline.row.delete');
    const rig = row('skeleton', { elementId: 'rig' });
    const a = row('bone', { elementId: 'a', depth: 1, parentId: 'rig' });
    const b = row('bone', { elementId: 'b', depth: 2, parentId: 'a' });
    const d = row('drawing', { elementId: 'd' });
    const rows = [rig, a, b, d];
    expect(del(rowMenu(a, rows, ['a', 'b']))).toMatchObject({
      command: 'anim.bone.delete',
      params: { boneIds: ['a', 'b'] },
    });
    expect(del(rowMenu(a, rows, []))).toMatchObject({
      command: 'anim.bone.delete',
      params: { boneIds: ['a'] },
    });
    expect(del(rowMenu(rig, rows, []))).toMatchObject({
      command: 'anim.skeleton.delete',
      params: { skeletonId: 'rig' },
    });
    expect(del(rowMenu(a, rows, ['a', 'd']))).toMatchObject({
      command: 'element.delete',
      params: { elementIds: ['a', 'd'] },
    });
    expect(del(rowMenu(rig, rows, ['rig', 'd']))).toMatchObject({
      command: 'element.delete',
      params: { elementIds: ['rig', 'd'] },
    });
  });

  it("a particle effect's blocks: split and remove by the block at the frame, an append after the last (M7 C7.3b)", () => {
    const item = (m: TimelineMenu, id: string) => m.groups.flatMap((g) => g.items).find((i) => i.id === id);
    for (const [prefix, at] of [
      ['timeline.cell', (f: number) => cellMenu(SNOW, f)],
      ['timeline.row', (f: number) => rowMenu(SNOW, [SNOW], [], f)],
    ] as const) {
      const split = at(30);
      expect(item(split, `${prefix}.splitBlock`)).toMatchObject({
        label: 'Split Block Here',
        command: 'fx.block.add',
        params: { effectId: 'el_particleNature', frame: 30 },
      });
      expect(item(split, `${prefix}.removeBlock`)).toMatchObject({
        label: 'Remove Block (25 to 48)',
        command: 'fx.block.remove',
        params: { effectId: 'el_particleNature', frame: 30 },
      });
      const after = at(49);
      expect(item(after, `${prefix}.splitBlock`)).toMatchObject({ label: 'Add Block' });
      expect(item(after, `${prefix}.removeBlock`)).toMatchObject({ label: 'Remove Block' });
    }
    const ids = cellMenu(row('blur'), 3).groups.flatMap((g) => g.items.map((i) => i.id));
    expect(ids.filter((i) => i.includes('Block'))).toEqual([]);
  });

  it('the function editor opens on a curve, and says why a particle effect has none (SI-275)', () => {
    const item = (r: TimelineRow) =>
      rowMenu(r, [r], [])
        .groups.flatMap((g) => g.items)
        .find((i) => i.id === 'timeline.row.functionEditor');
    expect(item(row('blur'))).toMatchObject({ params: { nodeId: 'el_blur', channel: 'radius' } });
    expect(item(row('blur'))).not.toHaveProperty('unavailable');
    expect(item(SNOW)).toMatchObject({ unavailable: NO_CURVE });
  });

  it('offer Attach to Next Object only when the next row can be a parent', () => {
    const a = row('drawing', { elementId: 'a' });
    const peg = row('peg', { elementId: 'p' });
    const has = (m: TimelineMenu) =>
      m.groups.some((g) => g.items.some((i) => i.id === 'timeline.row.attachNext'));
    expect(has(rowMenu(a, [a, peg], []))).toBe(true);
    expect(has(rowMenu(peg, [peg, a], []))).toBe(false);
  });
});
