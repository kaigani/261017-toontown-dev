// @vitest-environment node
// M6 C6.2b (design note 10 §3): the function editor's plot read strictly, hit-tested, drawn; the gestures' modifiers
// (SI-237, SI-241) and the dragged key's edit (a timing drag stops one frame short of its neighbours, 05 §11.3).
import { describe, expect, it } from 'vitest';

import { dragEdit, editorStateOf, functionOf, plotAction } from './FunctionEditorPanel';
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
    const count = (name: string) => () => {
      calls[name] = (calls[name] ?? 0) + 1;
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
