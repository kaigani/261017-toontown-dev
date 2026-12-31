// @vitest-environment node
/// <reference types="node" />
// The scene answer's corpus (docs/canvas-format.md §11.7; M4 C4.3a): every valid answer decodes to its members, and
// one corrupt answer per rule R1-R7 (and per member R7 names) is refused for its field.
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import { parseWireJson } from '../ipc/wireJson';
import {
  assembleSceneAnswer,
  entryMatrix,
  heldOf,
  knownOf,
  parseSceneAnswer,
  residentKey,
  skinOutlineKey,
} from './scene';

const here = fileURLToPath(new URL('./', import.meta.url));
const dir = (sub: string) => `${here}testdata/scene/${sub}/`;
const load = (sub: string, name: string): unknown =>
  parseWireJson(readFileSync(`${dir(sub)}${name}`, 'utf8'));

describe('the scene answer, form 1.1 (§11)', () => {
  it('decodes a Drawing view answer of form 1.0 and 1.1 alike', () => {
    const a = parseSceneAnswer(load('valid', 'drawing-1.0.json'));
    const b = parseSceneAnswer(load('valid', 'drawing-1.1.json'));
    expect(a.scene.sceneForm).toBe('1.0');
    expect(b.scene.sceneForm).toBe('1.1');
    for (const s of [a.scene, b.scene]) {
      expect(s.viewType).toBe('drawing');
      expect(s.camera).toBeNull();
      expect(s.overlays).toBeNull();
      expect(s.entries[0]?.matrix).toBeUndefined();
    }
    expect(b.scene.entries).toEqual(a.scene.entries);
  });

  it('decodes a Camera view answer: occurrences with their elements and matrices, the camera, the overlays', () => {
    const s = parseSceneAnswer(load('valid', 'camera.json')).scene;
    expect(s.viewType).toBe('camera');
    expect(s.frame).toBe(12);
    expect(s.entries.map((e) => e.elementId)).toEqual([
      'el_01K742SG12CTMHXEB7TY99G4XV',
      'el_01K742SG11W3SGB8Q1H50W74VB',
      'el_01K742SG11W3SGB8Q1H50W74VC',
    ]);
    expect(s.entries[1]?.matrix).toEqual([1.4, 0.5, 0.5, -1.4, 900, 520]);
    expect(s.camera).toEqual({
      elementId: 'el_01K742SG0ZZYY8HE4MW501XMJV',
      size: [1920, 1080],
      cameraToView: [0.47, 0.17, -0.17, 0.47, 12, 30],
    });
    expect(s.overlays?.cameraFrame).toEqual([0, 0, 1920, 1080]);
    expect(s.overlays?.otherCameras[0]).toHaveLength(4);
    expect(s.overlays?.selectionDisplay.boxHighlighting).toBe(true);
    expect(s.overlays?.currentOnTop).toBe(true);
  });

  it('decodes a Camera view without a camera (SI-147): no entries, the overlays', () => {
    const s = parseSceneAnswer(load('valid', 'camera-without-camera.json')).scene;
    expect(s.camera).toBeNull();
    expect(s.entries).toEqual([]);
    expect(s.overlays?.selectionUnion).toBeNull();
  });

  // Each corrupt answer and the field it must be refused for (a refusal for another reason would hide the rule).
  const refusedFor: Record<string, string> = {
    'R1-major.json': 'sceneForm',
    'R2-view-type.json': 'viewType',
    'R3-camera-singular.json': 'camera.cameraToView',
    'R3-camera-size.json': 'camera.size',
    'R3-frame.json': 'frame',
    'R4-entry-element.json': '/elementId',
    'R4-entry-matrix.json': '/matrix',
    'R4-no-camera-entries.json': 'a Camera view without a camera',
    'R5-box-order.json': 'min above max',
    'R5-overlays.json': 'overlays',
    'R5-selection-display.json': 'overlays.selectionDisplay',
    'R5-pivot.json': 'overlays.pivots',
    'R5-other-camera-corners.json': 'not four corners',
    'R6-drawing-camera.json': 'a Drawing view answer has no camera',
    'R6-drawing-matrix.json': 'a Drawing view entry has no matrix',
    'R7-opacity-above.json': 'opacity: outside 0-1',
    'R7-opacity-below.json': 'opacity: outside 0-1',
    'R7-background.json': 'background: not an RGBA8',
    'R7-tint.json': 'tint: not an RGBA8',
    'R7-colour.json': 'colours/',
    'R7-rev.json': '/rev: not an unsigned 64-bit integer',
    'R7-generation.json': 'generation: not an unsigned 64-bit integer',
    'R7-grid-type.json': 'grid.type: unknown',
    'R7-role.json': 'role: unknown',
    'R7-camera-role.json': 'is not a Camera view role',
    'R7-camera-drawing-pivot.json': 'drawingPivot: a Camera view answer has none',
    'R7-camera-selection.json': 'selection: a Camera view answer has none',
    'R7-camera-frame.json': 'overlays.cameraFrame',
    // Form 1.4 (§13.3; M6 C6.1c), each read against the parts the valid Top answer `top-1.5.json` leaves held.
    'R16-kept-not-held.json': 'staging/paths/0/kept: a part the window does not hold',
    'R17-top-form.json': 'sceneForm: a Top or Side view answer is form 1.5',
    'R18-path-stamp.json': 'staging/paths/0/stamp: not a stamp',
    'R19-thinned-at.json': 'ortho/thinnedAt: missing',
    // C61C-R1S-01 (§14.1): a Top furniture in plane units gives its four corners, not a box.
    'R20-top-furniture-box.json': 'staging/furniture/corners: missing',
    // Form 1.6 (§15.2; M6 C6.2b): a selected id names a drawn motion point.
    'R21-point-selection.json': 'staging/pointSelection/1: no drawn motion point',
    // Form 1.7 (§16.2; ruling F-83 item 6): the build sequence is an unsigned 64-bit integer.
    'R22-build-seq.json': 'buildSeq',
    // Form 1.8 (§17.2; ruling F-102 item 2): the Record tool's rotation handle is index 0.
    'R23-rotate-index.json': 'a rotation handle is index 0',
    // Form 1.9 (§19.3; M6 C6.3b): the skeletons and the skin entries.
    'R24-skeleton-twice.json': 'skeletons/1/id: given twice',
    'R24-skeleton-plane.json': 'skeletons/0/plane: a singular matrix',
    'R24-skeleton-d.json': 'skeletons/0/d: not a non-empty array',
    'R25-skin-stamp.json': 'entries/0/skin/stamp: not 16 lower-case hexadecimal digits',
    'R25-skin-state.json': 'entries/0/skin/state: unknown done',
    // F-127 item 6: a skin entry keeps its matrix in every state, so a payload that cannot be loaded is drawn undeformed.
    'R25-skin-ready-no-matrix.json': 'entries/0/matrix',
    'R25-skin-ready-skeleton.json': "a ready skin's skeleton is not in skeletons",
    'R25-skin-pending-matrix.json': 'entries/0/matrix',
    'R26-skin-form.json': 'entries/0/skin: only in a Camera view answer of form 1.9 or later',
    'R26-skeletons-form.json': 'skeletons: only in a Camera view answer of form 1.9 or later',
    // Form 1.9 (§19.6): the bone overlay.
    'R27-bone-colour.json': 'staging/bones/0/colour: not an RGBA8',
    'R27-zone-points.json': 'staging/bones/0/zones/0/points: fewer than three',
    'R27-skeleton-id.json': 'staging/bones/0/skeletonId: empty',
    'R27-bone-selected.json': 'staging/bones/0/bones/0/selected: not a boolean',
    // Form 1.9 (§19.7; ruling F-126): an outline entry's deformed outline.
    'R28-outline-pose.json': 'entries/3/skinOutline/pose: not 16 lower-case hexadecimal digits',
    'R28-outline-skeleton.json': 'entries/3/skinOutline/skeletonId: not in skeletons',
    'R28-outline-not-outline.json': 'entries/3/skinOutline: only on an outline entry',
    // Form 1.11 (§24; M7 C7.2b): the picture with its effects.
    'R30-draws-form.json': 'effectOnly: only true, in a Camera view answer of form 1.11',
    'R30-limit-beside-draws.json': 'drawsLimit: beside draws',
    'R30-limit-unknown.json': 'drawsLimit: unknown',
    'R30-effect-only-false.json': 'entries/0/effectOnly: only true',
    'R31-entry-index.json': 'draws/1/entry: not an entry',
    'R31-current-false.json': '/current: not true',
    'R31-current-entry.json': '/current: beside an entry',
    'R31-current-twice.json': '/current: the current drawing is an entry',
    'R31-copy-missing.json': 'copy: not the shadows around it',
    'R31-copy-order.json': 'copy: not the shadows around it',
    'R31-copy-plane.json': 'copy/0/plane: a singular matrix',
    'R31-colour-mult.json': 'draws/1/colour/mult/3: outside 0 to 1',
    'R31-colour-add.json': 'draws/1/colour/add/2: outside -255 to 255',
    'R32-scope.json': 'draws/0/scope: unknown',
    'R32-effect-id.json': 'draws/0/effectId: not an id',
    'R32-inverted.json': '/inverted: not a boolean',
    'R32-radius.json': '/radius: outside 0 to 100',
    'R32-angle.json': '/angle: not a finite number',
    'R32-rgb.json': '/rgb: not an RGB8 triple',
    'R32-opacity.json': '/opacity: outside 0 to 1',
    'R32-matrix.json': '/matrix: a singular matrix',
    'R32-nesting.json': 'nested deeper than 32',
    'R33-twice.json': 'entries/2: drawn 2 times in draws, not once',
    'R33-never.json': 'entries/2: drawn 0 times in draws, not once',
    'R33-effect-only-in-place.json': 'draws/2/entry: effectOnly, drawn in place',
    // Form 1.11 (§24.7): a Drop Shadow's handles.
    'R34-form.json': 'staging/shadow: only in a Camera view answer of form 1.11 or later',
    'R34-furniture.json': 'staging/shadow: beside furniture',
    'R34-effect-id.json': 'staging/shadow/effectId: not an id',
    'R34-matrix.json': 'staging/shadow/matrix: a singular matrix',
    'R34-plane.json': 'staging/shadow/plane: a singular matrix',
    'R34-bounds.json': 'staging/shadow/bounds: least above greatest',
    'R34-corners.json': 'staging/shadow/corners: not four points',
    'R34-handles.json': 'staging/shadow/handles: not a list of at most ten',
    'R34-handle-kind.json': 'staging/shadow/handles/0/kind: unknown',
    'R34-handle-index.json': "staging/shadow/handles/8/index: not a handle's",
    // §24.8 (ruling G-47 item 1): the project's opening.
    // Form 1.12 (§25.4; M7 C7.3b): a particle block's draw.
    'R36-form.json': 'draws/0/draws/0/particles: only in an answer of form 1.12 or later',
    'R36-not-object.json': 'draws/1/particles: not an object',
    'R36-entry.json': 'draws/1/particles: beside an entry',
    'R36-effect-id.json': 'draws/1/particles/effectId: not an id',
    'R36-block-id.json': 'draws/1/particles/blockId: not an id',
    'R36-stamp.json': 'draws/1/particles/stamp: not 16 lower-case hexadecimal digits',
    'R36-sprites.json': 'draws/1/particles/sprites: not 16 lower-case hexadecimal digits',
    'R36-opacity.json': 'draws/1/particles/opacity: outside 0 to 1',
    'R36-background.json': 'draws/1/particles/background: not two colours',
    'R36-background-colour.json': 'draws/1/particles/background/1: not an RGBA8',
    'R36-copy.json': 'draws/0/draws/0/copy: not the shadows around it',
    'R35-opening.json': 'opening: ',
    // Form 1.12 (§25.8): what the selection carries.
    'R37-form.json': 'staging/carried: only in a Camera view answer of form 1.12 or later',
    'R37-not-array.json': 'staging/carried: not an array',
    'R37-node-id.json': 'staging/carried/0/nodeId: empty',
    'R37-pivot.json': 'staging/carried/0/pivot: not a point',
    'R37-elements.json': 'staging/carried/0/elements: not an array',
    'R37-element-id.json': 'staging/carried/0/elements/1/elementId: ',
    'R37-nearer.json': 'staging/carried/0/elements/0/nearer: not positive',
  };
  const corrupt = readdirSync(dir('corrupt')).filter((n) => n.endsWith('.json'));
  it('has a corrupt answer for each rule R1-R7, each with the field it is refused for', () => {
    for (const r of [
      'R1',
      'R2',
      'R3',
      'R4',
      'R5',
      'R6',
      'R7',
      'R16',
      'R17',
      'R18',
      'R19',
      'R24',
      'R25',
      'R26',
      'R28',
    ])
      expect(corrupt.some((n) => n.startsWith(r))).toBe(true);
    expect([...corrupt].sort()).toEqual(Object.keys(refusedFor).sort());
  });
  for (const name of corrupt) {
    it(`refuses ${name} for ${refusedFor[name] ?? '?'}`, () => {
      let error: unknown = null;
      try {
        parseSceneAnswer(assembleSceneAnswer(load('corrupt', name), heldOf(load('valid', 'top-1.5.json'))));
      } catch (e) {
        error = e;
      }
      expect(error).toBeInstanceOf(TypeError);
      expect((error as TypeError).message).toContain(refusedFor[name] ?? '?');
    });
  }
});

describe('the scene answer, forms 1.4 and 1.5: cut down to what changed (§13), in plane units (§14)', () => {
  it('decodes a Top answer with its stamps, and holds its parts by them', () => {
    const raw = load('valid', 'top-1.5.json');
    const a = parseSceneAnswer(raw).scene;
    expect(a.sceneForm).toBe('1.5');
    expect(a.segmentsStamp).toMatch(/^[0-9a-f]{16}$/);
    expect(a.staging?.paths.every((p) => /^[0-9a-f]{16}$/.test(p.stamp ?? ''))).toBe(true);
    const held = heldOf(raw);
    expect(held.paths.size).toBe(a.staging?.paths.length);
    expect(knownOf(held)).toEqual({
      paths: Object.fromEntries((a.staging?.paths ?? []).map((p) => [p.nodeId, p.stamp])),
      segments: a.segmentsStamp,
    });
  });

  it("form 1.8 lists the Record tool's rotation handle (§17); an older form refuses it; at most one", () => {
    const raw = load('valid', 'camera-1.8-record.json');
    const f = parseSceneAnswer(raw).scene.staging?.furniture;
    const rotate = f?.handles.filter((h) => h.kind === 'rotate') ?? [];
    expect(rotate).toHaveLength(1);
    expect(rotate[0]?.index).toBe(0);
    expect(rotate[0]?.at[1]).toBeLessThan(f?.box[1] ?? 0);
    const older = JSON.parse(JSON.stringify(raw)) as { scene: Record<string, unknown> };
    older.scene['sceneForm'] = '1.7';
    expect(() => parseSceneAnswer(older)).toThrow('kind: unknown rotate');
    const two = JSON.parse(JSON.stringify(raw)) as {
      scene: { staging: { furniture: { handles: unknown[] } } };
    };
    const hs = two.scene.staging.furniture.handles;
    hs.push(hs[hs.length - 1]);
    expect(() => parseSceneAnswer(two)).toThrow('more than one rotation handle');
  });

  it('form 1.9 names a skin entry and its skeleton (§19.1): every skin entry keeps its matrix (F-127 item 6)', () => {
    const s = parseSceneAnswer(load('valid', 'camera-1.9-skin.json')).scene;
    expect(s.entries[0]?.skin).toEqual({
      skeletonId: 'el_01K7SKE1ET0N00000000000000',
      stamp: '0f1e2d3c4b5a6978',
      state: 'ready',
      // The parser copies the skeleton's plane onto the ready entry: its deformed vertices are drawn through it.
      plane: s.skeletons?.[0]?.plane,
    });
    // The undeformed placement, drawn while the payload loads or after it failed (§19.2).
    expect(s.entries[0]?.matrix).toEqual([1.2, 0, 0, -1.2, 400, 500]);
    expect(entryMatrix(s.entries[0] ?? {})).toEqual(s.skeletons?.[0]?.plane);
    expect(residentKey(s.entries[0] ?? { drawingId: '', outline: false })).toMatch(/#skin:el_/);
    // The canvas model's choice wins: the drawing's own TTRD through the matrix.
    const e = s.entries[0];
    if (!e?.matrix) throw new Error('no entry');
    const rigid = { ...e, drawn: { key: e.drawingId, matrix: e.matrix } };
    expect(residentKey(rigid)).toBe(e.drawingId);
    expect(entryMatrix(rigid)).toEqual(e.matrix);
    expect(s.skeletons?.[0]?.d).toHaveLength(2);
    const p = parseSceneAnswer(load('valid', 'camera-1.9-skin-pending.json')).scene;
    expect(p.entries[0]?.skin?.state).toBe('pending');
    expect(p.entries[0]?.matrix).toBeDefined();
    expect(residentKey(p.entries[0] ?? { drawingId: '', outline: false })).toBe(p.entries[0]?.drawingId);
    expect(p.skeletons ?? null).toBeNull();
    const big = parseSceneAnswer(load('valid', 'camera-1.9-skin-too-large.json')).scene;
    expect(big.entries[0]?.skin?.state).toBe('tooLarge');
    expect(entryMatrix(big.entries[0] ?? {})).toEqual(p.entries[0]?.matrix);
    expect(residentKey(big.entries[0] ?? { drawingId: '', outline: false })).toBe(big.entries[0]?.drawingId);
  });

  it("form 1.9 reads an outline entry's deformed outline (§19.7): its pose, the skeleton's plane", () => {
    const s = parseSceneAnswer(load('valid', 'camera-1.9-skin-outline.json')).scene;
    const o = s.entries[3];
    expect(o?.outline).toBe(true);
    expect(o?.skinOutline).toEqual({
      skeletonId: s.skeletons?.[0]?.id,
      pose: '7a6b5c4d3e2f1a0b',
      plane: s.skeletons?.[0]?.plane,
    });
    expect(skinOutlineKey(o ?? { drawingId: '' })).toBe(
      `${o?.drawingId ?? ''}#outline:${o?.elementId ?? ''}@7a6b5c4d3e2f1a0b`,
    );
    // Undeformed until the canvas model chooses the deformed outline (`drawn`).
    expect(residentKey(o ?? { drawingId: '', outline: false })).toBe(`${o?.drawingId ?? ''}#outline`);
    expect(entryMatrix(o ?? {})).toEqual(o?.matrix);
    expect(s.entries[0]?.skinOutline).toBeUndefined();
  });

  it('form 1.9 reads the bone overlay (§19.6): each skeleton with its colour, bones, root marker and zones', () => {
    const st = parseSceneAnswer(load('valid', 'camera-1.9-bones.json')).scene.staging;
    const sk = st?.bones?.[0];
    expect(sk?.colour).toEqual([127, 163, 200, 255]);
    expect(sk?.bones.map((b) => b.parentBoneId)).toEqual([null, 'el_01K7B0NE000000000000000001']);
    expect(sk?.rootMarker).toEqual([640, 360]);
    expect(sk?.zones[0]?.points).toHaveLength(4);
    expect(st?.furniture?.handles.map((h) => h.kind)).toEqual(['boneRoot', 'boneTip']);
  });

  it("form 1.9 reads the bone tools' handle kinds (§19.6); a region vertex's index is its place; 1.8 refuses them", () => {
    const raw = load('valid', 'camera-1.9-skin.json') as {
      scene: { staging: { furniture: { handles: unknown[] } } };
    };
    const bone = JSON.parse(JSON.stringify(raw)) as typeof raw;
    bone.scene.staging.furniture.handles = [
      { kind: 'boneRoot', index: 0, at: [10, 10] },
      { kind: 'boneTip', index: 0, at: [40, 10] },
      { kind: 'regionVertex', index: 5, at: [20, 30] },
    ];
    const kinds = parseSceneAnswer(bone).scene.staging?.furniture?.handles.map((h) => h.kind);
    expect(kinds).toEqual(['boneRoot', 'boneTip', 'regionVertex']);
    const older = JSON.parse(JSON.stringify(bone)) as { scene: Record<string, unknown> };
    older.scene['sceneForm'] = '1.8';
    delete older.scene['skeletons'];
    (older.scene['entries'] as Record<string, unknown>[]).forEach((e) => {
      delete e['skin'];
      e['matrix'] = [1, 0, 0, 1, 0, 0];
    });
    expect(() => parseSceneAnswer(older)).toThrow('kind: unknown boneRoot');
  });

  it("form 1.10 names the Edit Texture tool's manipulated object (§20.3, R29), one corpus answer per kind", () => {
    const kinds = { linear: 'linearGradient', radial: 'radialGradient', texture: 'texture' } as const;
    for (const [file, kind] of Object.entries(kinds)) {
      const s = parseSceneAnswer(load('valid', `drawing-1.10-${file}.json`)).scene;
      expect(s.sceneForm).toBe('1.10');
      expect(s.fillMapping?.kind).toBe(kind);
      expect(s.fillMapping?.locked).toBe(false);
      expect(s.fillMapping?.drawingId).toMatch(/^dr_/);
      expect(s.fillMapping?.objectId).toMatch(/^zn_/);
    }
    expect(parseSceneAnswer(load('valid', 'drawing-1.10-texture.json')).scene.fillMapping?.matrix).toEqual([
      100, 0, 0, -60, 700, 360,
    ]);
    // Absent or null: no manipulator.
    expect(parseSceneAnswer(load('valid', 'drawing-1.1.json')).scene.fillMapping).toBeNull();
  });

  it('R29 refuses a manipulator in an older form, in a Top view, and each member it cannot draw', () => {
    const raw = load('valid', 'drawing-1.10-texture.json') as { scene: Record<string, unknown> };
    const variant = (edit: (s: Record<string, unknown>, fm: Record<string, unknown>) => void) => {
      const v = JSON.parse(JSON.stringify(raw)) as { scene: Record<string, unknown> };
      edit(v.scene, v.scene['fillMapping'] as Record<string, unknown>);
      return v;
    };
    const cases: [ReturnType<typeof variant>, string][] = [
      [
        variant((s) => {
          s['sceneForm'] = '1.9';
        }),
        'fillMapping: only in a Drawing or Camera view answer of form 1.10 or later',
      ],
      [
        variant((s) => {
          s['fillMapping'] = [];
        }),
        'fillMapping: not an object',
      ],
      [
        variant((_, fm) => {
          fm['objectId'] = '';
        }),
        'fillMapping: an empty id',
      ],
      [
        variant((_, fm) => {
          delete fm['drawingId'];
        }),
        'fillMapping.drawingId: not a string',
      ],
      [
        variant((_, fm) => {
          fm['kind'] = 'solid';
        }),
        'fillMapping.kind: unknown solid',
      ],
      [
        variant((_, fm) => {
          fm['matrix'] = [1, 2, 2, 4, 0, 0];
        }),
        'fillMapping.matrix: a singular matrix',
      ],
      [
        variant((_, fm) => {
          fm['matrix'] = [1, 0, 0, 1, 0];
        }),
        'fillMapping.matrix: not a matrix',
      ],
      [
        variant((_, fm) => {
          fm['locked'] = 'no';
        }),
        'fillMapping.locked: not a boolean',
      ],
    ];
    for (const [v, message] of cases) expect(() => parseSceneAnswer(v), message).toThrow(message);
    const top = JSON.parse(JSON.stringify(load('valid', 'top-1.7.json'))) as {
      scene: Record<string, unknown>;
    };
    top.scene['sceneForm'] = '1.10';
    top.scene['fillMapping'] = raw.scene['fillMapping'];
    expect(() => parseSceneAnswer(top)).toThrow('fillMapping: only in a Drawing or Camera view answer');
  });

  it('form 1.7 carries the build sequence (§16); an older form has none; 1.7 requires it', () => {
    const raw = load('valid', 'top-1.7.json');
    expect(parseSceneAnswer(raw).scene.buildSeq).toBe(42n);
    expect(parseSceneAnswer(load('valid', 'top-1.5.json')).scene.buildSeq).toBeNull();
    const missing = JSON.parse(JSON.stringify(raw)) as { scene: Record<string, unknown> };
    delete missing.scene['buildSeq'];
    expect(() => parseSceneAnswer(missing)).toThrow('buildSeq');
  });

  it('form 1.6 names the selected motion points it draws (§15); an older form has none; 1.6 requires the member', () => {
    const raw = load('valid', 'top-1.6-point-selection.json');
    const a = parseSceneAnswer(raw).scene;
    expect(a.sceneForm).toBe('1.6');
    const drawn = (a.staging?.paths ?? []).flatMap((p) => p.motionPoints.map((m) => m.id));
    expect(a.staging?.pointSelection).toEqual(drawn.slice(0, 2));
    expect(parseSceneAnswer(load('valid', 'top-1.5.json')).scene.staging?.pointSelection).toEqual([]);
    const missing = JSON.parse(JSON.stringify(raw)) as { scene: { staging: Record<string, unknown> } };
    delete missing.scene.staging['pointSelection'];
    expect(() => parseSceneAnswer(missing)).toThrow('staging/pointSelection: missing');
  });

  it("draws the kernel's furniture box through a rotated mapping (C61C-R1S-01, §14.1)", () => {
    // The kernel's box in view pixels is [400, 200, 560, 300]; the answer gives its four corners in plane units
    // through a mapping rotated by 37.3 degrees (`top-1.5-rotated.json`).
    const a = parseSceneAnswer(load('valid', 'top-1.5-rotated.json')).scene;
    const f = a.staging?.furniture;
    const want = [400, 200, 560, 300];
    f?.box.forEach((v, i) => {
      expect(v).toBeCloseTo(want[i] ?? NaN, 2);
    });
    expect(f?.corners ?? null).toBeNull();
    for (const h of f?.handles ?? []) {
      expect(h.at[0]).toBeGreaterThanOrEqual(400 - 1e-2);
      expect(h.at[0]).toBeLessThanOrEqual(560 + 1e-2);
      expect(h.at[1]).toBeGreaterThanOrEqual(200 - 1e-2);
      expect(h.at[1]).toBeLessThanOrEqual(300 + 1e-2);
    }
    // The plane parts keep the corners, in the view box's order (the anchored drawing's).
    expect(a.plane?.staging?.furniture?.corners?.length).toBe(4);
  });

  it('maps a form 1.5 answer from plane units to view pixels by its planeToView (§14)', () => {
    const a = parseSceneAnswer(load('valid', 'top-1.5.json')).scene;
    expect(a.ortho?.thinnedAt).toBe(160);
    const path = a.staging?.paths[0];
    const last = path?.motionPoints.find((q) => q.frame === 24);
    // Bob's last keyframe at plane (4, 0); planeToView [160, 0, 0, -160, 480, 270].
    expect(last?.at[0]).toBeCloseTo(1120, 6);
    expect(last?.at[1]).toBeCloseTo(270, 6);
  });

  it('assembles an answer whose parts are kept into the answer it stands for', () => {
    const whole = load('valid', 'top-1.5.json');
    const kept = load('valid', 'top-1.5-kept.json');
    const assembled = assembleSceneAnswer(kept, heldOf(whole));
    expect(parseSceneAnswer(assembled)).toEqual(parseSceneAnswer(whole));
  });

  it('refuses a kept answer read with nothing held (R16): the window asks again without known', () => {
    expect(() =>
      assembleSceneAnswer(load('valid', 'top-1.5-kept.json'), { paths: new Map(), segments: null }),
    ).toThrow('a part the window does not hold');
  });
});
