// @vitest-environment node
// A bone tool's drag preview in the window (M6 C6.3 fix pass; ruling F-131 item 1; design note 13 §11): the answer of
// `scene_bone_preview` is read with the scene answer's own rules; the view draws its overlay and furniture in place of
// the answer's; the canvas model redraws a held skin with its matrices only while the skin's stamp is unchanged, and
// the answer's matrices again when the preview ends.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { bonePreviewOf, isBoneGrab, withBonePreview } from './bonePreview';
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
