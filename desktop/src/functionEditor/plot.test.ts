// @vitest-environment node
// M6 C6.2b (design note 10 §3): the function editor's plot read strictly, hit-tested, drawn; the gestures' modifiers
// (SI-237, SI-241) and the dragged key's edit (a timing drag stops one frame short of its neighbours, 05 §11.3).
import { describe, expect, it } from 'vitest';

import {
  dragEdit,
  editorStateOf,
  functionOf,
  grabbedOf,
  handleFields,
  handleOffset,
  plotAction,
  regrab,
} from './editor';
import { drawPlot, frameAt, hitTest, parsePlot, timingRange, valueAt, type PlotContext } from './plot';

const answer = {
  nodeId: 'el_bob',
  channel: 'rotation',
  projection: '',
  frames: [0, 40],
  values: [-10, 10],
  width: 400,
  height: 200,
  curve: Array.from({ length: 401 }, (_, x) => (x < 5 ? null : 100 - x / 8)),
  keys: [
    { id: 'ch_r/k1', frame: 4, value: 0, at: [40, 100], constant: false, right: [60, 90] },
    { id: 'ch_r/k2', frame: 20, value: 5, at: [200, 50], constant: true, left: [180, 60] },
    { id: 'ch_r/k3', frame: 30, value: -5, at: [300, 150], constant: false },
  ],
  controlPoints: [],
  currentFrame: { frame: 12, x: 120 },
  rulers: {
    frames: [
      { frame: 0, x: 0, label: '0' },
      { frame: 20, x: 200, label: '20' },
    ],
    values: [{ value: 0, y: 100, label: '0°' }],
  },
};

describe('the function editor plot (05 §11.2)', () => {
  it('reads the answer strictly, the key ids included (F-80)', () => {
    const p = parsePlot(answer);
    expect(p.keys.map((k) => k.id)).toEqual(['ch_r/k1', 'ch_r/k2', 'ch_r/k3']);
    expect(p.keys[0]?.right).toEqual([60, 90]);
    expect(p.keys[2]?.left).toBeNull();
    expect(p.curve[0]).toBeNull();
    expect(() => parsePlot({ ...answer, keys: [{ frame: 'x' }] })).toThrow(TypeError);
    expect(() => parsePlot({ ...answer, rulers: null })).toThrow(TypeError);
  });

  it('hit-tests handles over keys, then keys, then the curve', () => {
    const p = parsePlot(answer);
    expect(hitTest(p, 60, 90)).toEqual({ kind: 'handle', index: 0, side: 'right' });
    expect(hitTest(p, 41, 101)).toEqual({ kind: 'key', index: 0 });
    const onCurve = hitTest(p, 100, (p.curve[100] ?? 0) + 2);
    expect(onCurve.kind).toBe('curve');
    expect(hitTest(p, 100, 5)).toEqual({ kind: 'none' });
    expect(frameAt(p, 200)).toBe(20);
    expect(valueAt(p, 100)).toBe(0);
  });

  it('a timing drag stops one frame short of the neighbours', () => {
    const p = parsePlot(answer);
    expect(timingRange(p, 1)).toEqual([5, 29]);
    const edit = dragEdit(p, { kind: 'key', index: 1 }, 'timing', 390, 50);
    expect(edit).toEqual({ frame: 20, newFrame: 29 });
    expect(dragEdit(p, { kind: 'key', index: 1 }, 'timing', 0, 50)).toEqual({ frame: 20, newFrame: 5 });
  });

  it('the interim modifiers (SI-237, SI-241): Alt adds on the curve and removes on a key; Ctrl duplicates; Shift times', () => {
    const none = { alt: false, primary: false, shift: false };
    expect(plotAction({ kind: 'curve', frame: 3 }, { ...none, alt: true }, false)).toBe('add');
    expect(plotAction({ kind: 'key', index: 0 }, { ...none, alt: true }, false)).toBe('remove');
    expect(plotAction({ kind: 'key', index: 0 }, none, false)).toBe('select');
    expect(plotAction({ kind: 'key', index: 0 }, { ...none, primary: true }, true)).toBe('duplicate');
    expect(plotAction({ kind: 'key', index: 0 }, { ...none, shift: true }, true)).toBe('timing');
    expect(plotAction({ kind: 'key', index: 0 }, none, true)).toBe('value');
    expect(plotAction({ kind: 'handle', index: 0, side: 'left' }, none, true)).toBe('handle');
    expect(plotAction({ kind: 'curve', frame: 3 }, none, true)).toBe('none');
  });

  it("a handle's drag gives its {dt, dv} from the key", () => {
    const p = parsePlot(answer);
    expect(dragEdit(p, { kind: 'handle', index: 0, side: 'right' }, 'handle', 80, 80)).toEqual({
      frame: 4,
      right: { dt: 4, dv: 2 },
    });
  });

  it('draws the curve once per run of columns, every key, and the current frame (operation counts)', () => {
    const calls: Record<string, number> = {};
    const ys: number[] = [];
    const count =
      (name: string) =>
      (...args: unknown[]) => {
        calls[name] = (calls[name] ?? 0) + 1;
        if ((name === 'lineTo' || name === 'moveTo') && typeof args[1] === 'number') ys.push(args[1]);
      };
    const ctx = {
      fillStyle: '',
      strokeStyle: '',
      lineWidth: 1,
      font: '',
      clearRect: count('clearRect'),
      fillRect: count('fillRect'),
      strokeRect: count('strokeRect'),
      beginPath: count('beginPath'),
      moveTo: count('moveTo'),
      lineTo: count('lineTo'),
      stroke: count('stroke'),
      fillText: count('fillText'),
      setLineDash: count('setLineDash'),
    } as unknown as PlotContext;
    drawPlot(ctx, parsePlot(answer), { grid: false, selected: [20] });
    // The background, three keys and two handle tips.
    expect(calls['fillRect']).toBe(1 + 3 + 2);
    // Three ruler labels.
    expect(calls['fillText']).toBe(3);
    // No more line segments than columns, handles and the current frame.
    expect(calls['lineTo'] ?? 0).toBeLessThanOrEqual(401 + 2 + 1);
    // F-99 item 8: and at least the curve itself: one segment between each two adjacent drawn columns, one move per
    // run of columns, and the curve's own rows among the points drawn (an empty curve would fail all three).
    const curve = parsePlot(answer).curve;
    let segments = 0;
    let runs = 0;
    curve.forEach((y, i) => {
      if (y === null) return;
      if (i > 0 && curve[i - 1] !== null) segments++;
      else runs++;
    });
    expect(segments).toBeGreaterThan(0);
    expect(calls['lineTo'] ?? 0).toBeGreaterThanOrEqual(segments);
    expect(calls['moveTo'] ?? 0).toBeGreaterThanOrEqual(runs);
    const drawn = curve.filter((y): y is number => y !== null);
    for (const y of [drawn[0], drawn[Math.floor(drawn.length / 2)], drawn[drawn.length - 1]]) {
      expect(ys.some((v) => Math.abs(v - (y ?? Number.NaN)) < 1e-9)).toBe(true);
    }
  });

  it('F-99 item 2: a grab follows the key by its id, and a key gone or changed under the drag ends it', () => {
    const p = parsePlot(answer);
    const g = grabbedOf(p, { kind: 'key', index: 1 });
    expect(g).toEqual({ kind: 'key', id: 'ch_r/k2', frame: 20, value: 5 });
    if (!g) throw new Error('no grab');
    // A key inserted before it (an agent's change): the grab finds its key at the new index.
    const inserted = parsePlot({
      ...answer,
      keys: [{ id: 'ch_r/k0', frame: 2, value: 1, at: [20, 90], constant: false }, ...answer.keys],
    });
    expect(regrab(inserted, g)).toEqual({ kind: 'key', index: 2 });
    // Its value changed under the drag, or the key gone: no hit, nothing to commit.
    const changed = parsePlot({
      ...answer,
      keys: answer.keys.map((k) => (k.id === 'ch_r/k2' ? { ...k, value: 6 } : k)),
    });
    expect(regrab(changed, g)).toBeNull();
    expect(
      regrab(parsePlot({ ...answer, keys: answer.keys.filter((k) => k.id !== 'ch_r/k2') }), g),
    ).toBeNull();
    // A handle keeps its side.
    const h = grabbedOf(p, { kind: 'handle', index: 0, side: 'right' });
    if (!h) throw new Error('no handle grab');
    expect(regrab(inserted, h)).toEqual({ kind: 'handle', index: 1, side: 'right' });
  });

  it("F-99 item 7: a handle's angle and length (05 lines 769-770) and back, in display units", () => {
    // Right handle 4 frames out, 4 units up: 45 degrees, length sqrt(32).
    const r = handleFields({ dt: 4, dv: 4 }, 'right', 1);
    expect(r.angle).toBeCloseTo(45, 9);
    expect(r.length).toBeCloseTo(Math.sqrt(32), 9);
    expect(handleOffset(r.angle, r.length, 'right', 1)).toEqual({ dt: 4, dv: 4 });
    // A left handle points back: 4 frames back, 4 units down is the same +45 degree slope.
    const l = handleFields({ dt: -4, dv: -4 }, 'left', 1);
    expect(l.angle).toBeCloseTo(45, 9);
    expect(handleOffset(l.angle, l.length, 'left', 1)).toEqual({ dt: -4, dv: -4 });
    // Display units: centimetres (2.54 a field) change the angle and the length, the offset back is in fields.
    const cm = handleFields({ dt: 2, dv: 1 }, 'right', 2.54);
    expect(cm.angle).toBeCloseTo((Math.atan2(2.54, 2) * 180) / Math.PI, 9);
    expect(handleOffset(cm.angle, cm.length, 'right', 2.54).dv).toBeCloseTo(1, 9);
    // Angles stay within -90 to +90; a vertical handle has no frame offset.
    expect(handleOffset(120, 2, 'right', 1)).toEqual({ dt: 0, dv: 2 });
    expect(handleFields({ dt: 0, dv: 0 }, 'right', 1)).toEqual({ angle: 0, length: 0 });
  });

  it("F-99 item 3: a control point's drag moves only its value", () => {
    const p = parsePlot({
      ...answer,
      controlPoints: [{ id: 'ch_p/mp_c', frame: 9.5, value: 3, at: [95, 70], selected: true }],
    });
    expect(p.controlPoints[0]?.selected).toBe(true);
    const none = { alt: false, primary: false, shift: false };
    expect(plotAction({ kind: 'controlPoint', index: 0 }, none, true)).toBe('point');
    expect(dragEdit(p, { kind: 'controlPoint', index: 0 }, 'point', 300, 50)).toEqual({
      frame: 9.5,
      value: valueAt(p, 50),
      pointId: 'ch_p/mp_c',
    });
    expect(grabbedOf(p, { kind: 'controlPoint', index: 0 })).toEqual({
      kind: 'controlPoint',
      id: 'ch_p/mp_c',
      frame: 9.5,
      value: 3,
    });
  });

  it('G-35 item 8: a key of a whole parameter is dragged to whole values', () => {
    const at = (plot: ReturnType<typeof parsePlot>) =>
      [50, 53, 58].map((y) => dragEdit(plot, { kind: 'key', index: 1 }, 'value', 200, y));
    const of = (...values: number[]) => values.map((value) => ({ frame: 20, value }));
    expect(at(parsePlot(answer))).toEqual(of(5, 4.7, 4.2));
    expect(at(parsePlot({ ...answer, whole: true }))).toEqual(of(5, 5, 4));
  });

  it('F-99 item 4: the static offset comes with the answer; absent, it is unknown', () => {
    expect(parsePlot({ ...answer, staticOffset: 2.5 }).staticOffset).toBe(2.5);
    expect(parsePlot(answer).staticOffset).toBeNull();
  });

  it('reads the editor state and names a path projection by its coordinate', () => {
    const s = editorStateOf({
      nodeId: 'el_bob',
      channel: 'position',
      projection: 'z',
      selectedFrames: [4],
      syncFrame: true,
      view: { grid: false, zoomX: 2, zoomY: 1, showPanel: true, showToolbars: true, panelSide: 'left' },
    });
    expect(s?.view.grid).toBe(false);
    expect(s && functionOf(s)).toBe('position.z');
    expect(functionOf({ channel: 'rotation', projection: '' })).toBe('rotation');
    expect(editorStateOf(null)).toBeNull();
  });
});
