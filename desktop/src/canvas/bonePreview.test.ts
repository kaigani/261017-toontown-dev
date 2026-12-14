// @vitest-environment node
// A bone tool's drag preview in the window (M6 C6.3 fix pass; ruling F-131 item 1; design note 13 §11): the answer of
// `scene_bone_preview` is read with the scene answer's own rules; the view draws its overlay and furniture in place of
// the answer's; the canvas model redraws a held skin with its matrices only while the skin's stamp is unchanged, and
// the answer's matrices again when the preview ends.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { BoneFeed, bonePreviewOf, isBoneGrab, withBonePreview, type BoneAskAt } from './bonePreview';
import type { DecodedDrawing } from './format';
import { CanvasModel, type CanvasHost, type ResidentSink } from './model';
import { parseSceneAnswer } from './scene';

const load = (name: string): unknown =>
  JSON.parse(readFileSync(new URL(`./testdata/scene/valid/${name}`, import.meta.url), 'utf8'));
const vector = (() => {
  const b = readFileSync(new URL('./testdata/skin/vector.ttsk', import.meta.url));
  return new Uint8Array(b.buffer, b.byteOffset, b.byteLength).slice();
})();
const ELEMENT = 'el_01K7SK1NE1EMENT00000000000';
const SKELETON = 'el_01K7SKE1ET0N00000000000000';

/** The bones answer's overlay and furniture, moved, as a preview answer. */
function previewAnswer(stamp: string, d: number[][]): Record<string, unknown> {
  const st = (load('camera-1.9-bones.json') as { scene: { staging: Record<string, unknown> } }).scene.staging;
  const bones = structuredClone(st['bones']) as { bones: { tip: number[] }[] }[];
  const first = bones[0]?.bones[0];
  if (first) first.tip = [700, 300];
  return {
    documentRev: 12,
    bones,
    furniture: st['furniture'],
    skins: [{ elementId: ELEMENT, skeletonId: SKELETON, stamp }],
    skeletons: [{ id: SKELETON, plane: [1, 0, 0, -1, 960, 540], d }],
  };
}

describe('the bone preview answer', () => {
  it('reads the overlay, the furniture, the stamps and the matrices, and replaces the answer’s in the scene', () => {
    const p = bonePreviewOf(previewAnswer('0f1e2d3c4b5a6978', [[1, 0, 0, 1, 0, 0]]));
    expect(p.bones[0]?.bones[0]?.tip).toEqual([700, 300]);
    expect(p.furniture?.handles.map((h) => h.kind)).toEqual(['boneRoot', 'boneTip']);
    expect(p.stamps.get(ELEMENT)).toBe('0f1e2d3c4b5a6978');
    expect(p.skeletons[0]?.d).toHaveLength(1);
    const scene = parseSceneAnswer(load('camera-1.9-bones.json')).scene;
    const shown = withBonePreview(scene, p);
    expect(shown.staging?.bones?.[0]?.bones[0]?.tip).toEqual([700, 300]);
    expect(scene.staging?.bones?.[0]?.bones[0]?.tip).not.toEqual([700, 300]);
    expect(withBonePreview(scene, null)).toBe(scene);
  });

  it('refuses a malformed answer naming its member', () => {
    const bad = previewAnswer('xyz', [[1, 0, 0, 1, 0, 0]]);
    expect(() => bonePreviewOf(bad)).toThrow('skins/0/stamp');
    const noD = previewAnswer('0f1e2d3c4b5a6978', []);
    expect(() => bonePreviewOf(noD)).toThrow('skeletons/0/d');
    expect(isBoneGrab({ kind: 'bone', part: 'tip' })).toBe(true);
    expect(isBoneGrab({ kind: 'content' })).toBe(false);
    expect(isBoneGrab(null)).toBe(false);
  });

  it("reads the selection's boxes and union and the outline poses, and draws the boxes in place of the answer's (design note 13 §12)", () => {
    const a = {
      ...previewAnswer('0f1e2d3c4b5a6978', [[1, 0, 0, 1, 0, 0]]),
      selectionBoxes: [[100, 120, 300, 260]],
      selectionUnion: [100, 120, 300, 260],
      outlines: [{ elementId: ELEMENT, pose: '7a6b5c4d3e2f1a0b' }],
    };
    const p = bonePreviewOf(a);
    expect(p.selectionBoxes).toEqual([[100, 120, 300, 260]]);
    expect(p.selectionUnion).toEqual([100, 120, 300, 260]);
    expect(p.outlines.get(ELEMENT)).toBe('7a6b5c4d3e2f1a0b');
    const scene = parseSceneAnswer(load('camera-1.9-bones.json')).scene;
    const shown = withBonePreview(scene, p);
    expect(shown.overlays?.selectionBoxes).toEqual([[100, 120, 300, 260]]);
    expect(shown.overlays?.selectionUnion).toEqual([100, 120, 300, 260]);
    expect(shown.overlays?.pivots).toEqual(scene.overlays?.pivots);
    // An answer without them (an older host) keeps the answer's boxes; malformed ones are refused by name.
    const bare = bonePreviewOf(previewAnswer('0f1e2d3c4b5a6978', [[1, 0, 0, 1, 0, 0]]));
    expect(bare.selectionBoxes).toBeNull();
    expect(bare.outlines.size).toBe(0);
    expect(withBonePreview(scene, bare).overlays).toBe(scene.overlays);
    expect(() => bonePreviewOf({ ...a, selectionBoxes: [[300, 120, 100, 260]] })).toThrow('selectionBoxes/0');
    expect(() => bonePreviewOf({ ...a, outlines: [{ elementId: ELEMENT, pose: 'P' }] })).toThrow(
      'outlines/0/pose',
    );
  });
});

class Host implements CanvasHost {
  scenes: ((v: unknown) => void)[] = [];
  skins: ((b: ArrayBuffer) => void)[] = [];
  canvasScene(): Promise<unknown> {
    return new Promise((resolve) => this.scenes.push(resolve));
  }
  canvasLoad(): Promise<ArrayBuffer> {
    return new Promise(() => undefined);
  }
  canvasSkin(): Promise<ArrayBuffer> {
    return new Promise((resolve) => this.skins.push(resolve));
  }
}

class Sink implements ResidentSink {
  uploads: string[] = [];
  drops: string[] = [];
  deforms: number[][] = [];
  upload(key: string, d: DecodedDrawing) {
    this.uploads.push(`${key}:${String(d.records.length)}`);
  }
  drop(key: string) {
    this.drops.push(key);
  }
  deform(_key: string, positions: Float32Array) {
    this.deforms.push(Array.from(positions));
  }
}

const flush = () => new Promise<void>((r) => setTimeout(r, 0));

describe('the held skin during a bone drag (§19.2; F-130 item 1)', () => {
  it('follows a pose preview, keeps its vertices for a rest preview, and returns to the answer at the end', async () => {
    const fixture = load('camera-1.9-skin.json') as {
      generation: number;
      scene: { entries: Record<string, unknown>[]; skeletons: { d: number[][] }[] };
    };
    const first = fixture.scene.entries[0] ?? {};
    fixture.scene.entries = [{ ...first, elementId: ELEMENT }];
    const host = new Host();
    const sink = new Sink();
    const model = new CanvasModel('cameraView', host, sink, { now: () => 0 });
    model.setGeneration(fixture.generation);
    model.frame();
    host.scenes[0]?.(fixture);
    await flush();
    model.frame();
    host.skins[0]?.(vector.slice().buffer);
    await flush();
    model.frame();
    const atAnswer = sink.deforms.at(-1);
    expect(atAnswer).toBeDefined();
    // A pose drag: the same stamp, a bone moved 10 du right: every weighted vertex follows.
    const moved = [
      [1, 0, 0, 1, 10, 0],
      [1, 0, 0, 1, 10, 0],
    ];
    expect(model.previewSkins(bonePreviewOf(previewAnswer('0f1e2d3c4b5a6978', moved)))).toBe(true);
    const during = sink.deforms.at(-1) ?? [];
    expect(during).not.toEqual(atAnswer);
    // A rest drag: another stamp; the held payload keeps its vertices.
    const n = sink.deforms.length;
    expect(model.previewSkins(bonePreviewOf(previewAnswer('1234123412341234', moved)))).toBe(false);
    expect(sink.deforms).toHaveLength(n);
    // The preview ends: the answer's matrices again.
    model.previewSkins(null);
    expect(sink.deforms.at(-1)).toEqual(atAnswer);
  });
});

// Ruling F-137 item 3 (C63B-R2S-03): a move made before the press answers is previewed when it answers, with no further
// move; item 4: every ask carries the stroke's points so far (the kernel's click rule reads them).
describe("the bone preview's feed", () => {
  it('asks the newest move when the press answers as a bone drag, then at each move, never after the release', () => {
    let ready = false;
    const points: [number, number][] = [[100, 100]];
    const asked: BoneAskAt[] = [];
    const feed = new BoneFeed(
      () => ready,
      () => points,
      (at) => asked.push(at),
    );
    feed.press();
    // Two moves before the press answers: nothing can be asked yet.
    points.push([104, 100]);
    feed.move({ x: 104, y: 100, modifiers: [] });
    points.push([110, 102]);
    feed.move({ x: 110, y: 102, modifiers: ['shift'] });
    expect(asked).toEqual([]);
    // The press answers as a bone grab; the pointer rests: the newest move is asked at once, with the stroke so far.
    ready = true;
    feed.answered();
    expect(asked).toEqual([
      {
        x: 110,
        y: 102,
        modifiers: ['shift'],
        samples: [
          [100, 100],
          [104, 100],
          [110, 102],
        ],
      },
    ]);
    // The samples are a copy: the collector's later points do not change what was asked.
    points.push([120, 104]);
    feed.move({ x: 120, y: 104, modifiers: [] });
    expect(asked[0]?.samples).toHaveLength(3);
    expect(asked[1]?.samples).toHaveLength(4);
    // The release: nothing more.
    ready = false;
    feed.move({ x: 130, y: 104, modifiers: [] });
    feed.answered();
    expect(asked).toHaveLength(2);
  });

  it('a press that answers before any move asks nothing until the pointer moves; a new press forgets the old move', () => {
    let ready = true;
    const asked: BoneAskAt[] = [];
    const feed = new BoneFeed(
      () => ready,
      () => [[0, 0]],
      (at) => asked.push(at),
    );
    feed.press();
    feed.answered();
    expect(asked).toEqual([]);
    ready = false;
    feed.move({ x: 5, y: 5, modifiers: [] });
    feed.press();
    ready = true;
    feed.answered();
    expect(asked).toEqual([]);
  });
});
