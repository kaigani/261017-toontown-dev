// @vitest-environment node
// Ruling F-137 item 2 (C63B-R2S-02; design note 13 §11): during a bone drag the handles are drawn where the dry run puts
// them, once. The Scale tool on a bone: the preview's furniture already has the tip handle at the pointer; the window's
// own Scale transform must not be applied to it again. Checked on the code the view runs: `sceneDragPreview` (the
// view's `previewAt`), then `sceneFrameParts` (the moving part's transform), at the handle's place.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { bonePreviewOf, withBonePreview } from './bonePreview';
import { apply, ViewTris } from './geometry';
import { parseSceneAnswer, type Scene } from './scene';
import { sceneDragPreview, type ScenePressState } from './sceneDragPreview';
import { sceneFrameParts } from './sceneParts';

/** The bones fixture's answer with Scale's furniture on its first bone (root (640, 360), tip (700, 360)): a box with
 *  height, so a press on the tip is on the box's right side and Scale's own preview is a real scale. */
function sceneWithScale(): { raw: { scene: { staging: Record<string, unknown> } }; scene: Scene } {
  const raw = JSON.parse(
    readFileSync(new URL('./testdata/scene/valid/camera-1.9-bones.json', import.meta.url), 'utf8'),
  ) as { scene: { staging: Record<string, unknown> } };
  raw.scene.staging['furniture'] = {
    tool: 'scene:scale',
    box: [640, 330, 700, 390],
    handles: [
      { kind: 'boneRoot', index: 0, at: [640, 360] },
      { kind: 'boneTip', index: 0, at: [700, 360] },
    ],
    pivot: null,
    circle: null,
  };
  return { raw, scene: parseSceneAnswer(raw).scene };
}

/** The dry run's answer for the tip dragged to (760, 360): the bone and its tip handle at the pointer. */
function dryRun(raw: { scene: { staging: Record<string, unknown> } }) {
  const bones = structuredClone(raw.scene.staging['bones']) as { bones: { tip: number[] }[] }[];
  const first = bones[0]?.bones[0];
  if (first) first.tip = [760, 360];
  return bonePreviewOf({
    documentRev: 12,
    bones,
    furniture: {
      tool: 'scene:scale',
      box: [640, 330, 760, 390],
      handles: [
        { kind: 'boneRoot', index: 0, at: [640, 360] },
        { kind: 'boneTip', index: 0, at: [760, 360] },
      ],
      pivot: null,
      circle: null,
    },
    skins: [],
    skeletons: [],
  });
}

const press: ScenePressState = { p: [700, 360], constrain: false, alternate: false, tempSelect: false };
const NOW: [number, number] = [760, 360];

/** Where the view draws a moving-part point `at` (furniture is in the moving part) for the preview `affine`. */
function drawnAt(affine: ReturnType<typeof sceneDragPreview>['affine'], at: readonly [number, number]) {
  const parts = sceneFrameParts(null, new ViewTris(), null, affine);
  const t = parts.moving?.transform;
  if (!t) throw new Error('no moving part');
  return apply(t, at[0], at[1]);
}

describe("a bone drag's handles are drawn once, where the dry run puts them (F-137 item 2)", () => {
  it('Scale on a bone: the tip handle is drawn at the pointer, not scaled again', () => {
    const { raw, scene } = sceneWithScale();
    const p = dryRun(raw);
    const shown = withBonePreview(scene, p);
    const tip = shown.staging?.furniture?.handles.find((h) => h.kind === 'boneTip')?.at;
    expect(tip).toEqual([760, 360]);
    // The view's `previewAt` reads the press answer's scene (`model.scene`); the dry run is drawn on top of it.
    const r = sceneDragPreview(scene, { kind: 'bone', part: 'tip' }, 'scene:scale', 'scale', press, NOW);
    expect(r).toEqual({ affine: null, elements: null });
    if (!tip) throw new Error('no tip handle');
    expect(drawnAt(r.affine, tip)).toEqual([760, 360]);
  });

  it('control: the same drag on content takes Scale’s own preview, which would put the handle away from the pointer', () => {
    const { raw, scene } = sceneWithScale();
    const shown = withBonePreview(scene, dryRun(raw));
    const tip = shown.staging?.furniture?.handles.find((h) => h.kind === 'boneTip')?.at;
    if (!tip) throw new Error('no tip handle');
    const r = sceneDragPreview(scene, { kind: 'content' }, 'scene:scale', 'scale', press, NOW);
    expect(r.affine).not.toBeNull();
    // Scale's own preview stretches the answer's furniture to the pointer (about the selection's pivot): applied to the
    // dry run's tip handle, already at the pointer, it would draw the handle well away from it (the defect).
    const [x, y] = drawnAt(r.affine, tip);
    expect(Math.hypot(x - NOW[0], y - NOW[1])).toBeGreaterThan(30);
  });

  // The live review's step 20 (F-138 item 1's second part): a held Bone manipulator drag with the skin selected moved the
  // skin, its outline and the selection box by the pointer's delta, (+10, -20), until the release: the selection's move
  // preview applied over the dry run. A bone grab takes no affine, whatever the tool and the selection.
  it('every tool that grabs a bone takes the dry run alone', () => {
    const { scene } = sceneWithScale();
    for (const tool of [
      'scale',
      'rotate',
      'skew',
      'transform',
      'select',
      'boneManipulate',
      'boneSetup',
      'boneInverse',
      'boneInfluence',
    ]) {
      const r = sceneDragPreview(scene, { kind: 'bone', part: 'body' }, `scene:${tool}`, tool, press, NOW);
      expect(r, tool).toEqual({ affine: null, elements: null });
    }
  });
});
