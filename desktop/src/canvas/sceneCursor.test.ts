// The scene tools' hover cursor (05 line 359; design note 4 §3.2; M6 C6.1b): the kernel's hit order and radii over the
// answer's furniture, in view pixels.
import { describe, expect, it } from 'vitest';

import { boneToolUnavailable, pressIgnored, sceneCursor } from './sceneCursor';
import type { StagingFurniture } from './sceneStaging';

const box = [100, 100, 200, 160] as [number, number, number, number];
const corners = [
  [100, 100],
  [200, 100],
  [200, 160],
  [100, 160],
] as [number, number][];
const mids = [
  [150, 100],
  [200, 130],
  [150, 160],
  [100, 130],
] as [number, number][];

const furniture = (tool: string, extra: Partial<StagingFurniture> = {}): StagingFurniture => ({
  tool,
  box,
  handles: [
    ...corners.map((at, index) => ({ kind: 'corner' as const, index, at })),
    ...mids.map((at, index) => ({ kind: 'side' as const, index, at })),
  ],
  pivot: null,
  circle: null,
  ...extra,
});

describe('the scene hover cursor', () => {
  it('Record (form 1.8; F-102 item 2): the rotation handle above the box and the corner zone show the rotate cursor', () => {
    const f = furniture('scene:record');
    const withHandle: StagingFurniture = {
      ...f,
      handles: [...f.handles, { kind: 'rotate', index: 0, at: [150, 76] }],
    };
    expect(sceneCursor(withHandle, [], [151, 77])).toBe('grab');
    // The rotation zone outside a corner records rotation too (the kernel's `Handle::Rotate`).
    expect(sceneCursor(withHandle, [], [92, 92])).toBe('grab');
    expect(sceneCursor(withHandle, [], [101, 101])).toBe('nwse-resize');
  });

  it('Transform: corners and sides scale, inside moves, outside a corner rotates, the pivot moves the pivot', () => {
    const f = furniture('scene:transform', { pivot: [150, 130] });
    expect(sceneCursor(f, [], [101, 101])).toBe('nwse-resize');
    expect(sceneCursor(f, [], [199, 101])).toBe('nesw-resize');
    expect(sceneCursor(f, [], [150, 99])).toBe('ns-resize');
    expect(sceneCursor(f, [], [201, 130])).toBe('ew-resize');
    expect(sceneCursor(f, [], [150, 130])).toBe('crosshair');
    expect(sceneCursor(f, [], [140, 120])).toBe('move');
    expect(sceneCursor(f, [], [212, 90])).toBe('grab');
    expect(sceneCursor(f, [], [260, 260])).toBe('');
  });

  it('Select shows no pivot handle; Skew has no corners nor rotation zone; skew handles shear along their side', () => {
    expect(sceneCursor(furniture('scene:select', { pivot: [150, 130] }), [], [150, 130])).toBe('move');
    const skew = furniture('scene:skew', {
      handles: [
        { kind: 'skew', index: 0, at: [150, 88] },
        { kind: 'skew', index: 1, at: [212, 130] },
      ],
    });
    expect(sceneCursor(skew, [], [150, 88])).toBe('ew-resize');
    expect(sceneCursor(skew, [], [212, 130])).toBe('ns-resize');
    expect(sceneCursor(skew, [], [212, 90])).toBe('');
  });

  it('Rotate: anywhere around its circle rotates, except on the pivot', () => {
    const f = furniture('scene:rotate', {
      handles: [],
      pivot: [150, 130],
      circle: { centre: [150, 130], radius: 70 },
    });
    expect(sceneCursor(f, [], [400, 400])).toBe('grab');
    expect(sceneCursor(f, [], [150, 130])).toBe('crosshair');
  });

  it('a frame marker shows the pointing hand; nothing under the pointer leaves the default', () => {
    expect(sceneCursor(null, [[50, 50]], [52, 51])).toBe('pointer');
    expect(sceneCursor(null, [[50, 50]], [60, 60])).toBe('');
  });
});

describe('the bone tools outside the Camera view (05 line 967; design note 13 §2)', () => {
  it('show the tool unavailable in the Top and Side views only', () => {
    for (const tool of [
      'boneCreate',
      'boneSetup',
      'boneManipulate',
      'boneInverse',
      'boneForward',
      'boneInfluence',
      'boneParent',
    ]) {
      expect(boneToolUnavailable('top', tool)).toBe(true);
      expect(boneToolUnavailable('side', tool)).toBe(true);
      expect(boneToolUnavailable('camera', tool)).toBe(false);
    }
    expect(boneToolUnavailable('top', 'transform')).toBe(false);
  });

  // Ruling F-130 item 6 (C63B-R1S-06; design note 13 §2, "a press does nothing"): the view ignores a bone tool's press
  // in Top and Side whole (no collector, no scene press, no preview); the temporary pan still pans; other tools press.
  it("a bone tool's press in Top or Side is ignored, the temporary pan is not", () => {
    for (const tool of [
      'boneCreate',
      'boneSetup',
      'boneManipulator',
      'boneInverse',
      'boneParent',
      'boneInfluence',
    ]) {
      expect(pressIgnored('top', tool, false)).toBe(true);
      expect(pressIgnored('side', tool, false)).toBe(true);
      expect(pressIgnored('top', tool, true)).toBe(false);
      expect(pressIgnored('camera', tool, false)).toBe(false);
    }
    expect(pressIgnored('top', 'transform', false)).toBe(false);
    expect(pressIgnored('side', 'select', false)).toBe(false);
  });
});
