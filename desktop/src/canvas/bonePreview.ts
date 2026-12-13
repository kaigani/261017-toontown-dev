// A bone tool's drag preview (M6 C6.3 fix pass; ruling F-131 item 1; design note 13 §11): `scene_bone_preview` runs the
// release's own commands as a dry run and answers, from the staged document, the Camera view's bone overlay and bone
// furniture (`staging.bones` and `staging.furniture`'s forms, §19.6), each skin element's stamp, and each skinned
// skeleton's plane and D_i (`skeletons`' form, §19.1). The view draws the overlay and furniture from it while the drag
// lasts; the canvas model redraws a held skin with its matrices only while the skin's stamp is the payload's.

import type { Scene, SceneSkeleton } from './scene';
import { skeletonsOf } from './scene';
import { bonesOf, furnitureOf, type StagingFurniture, type StagingSkeleton } from './sceneStaging';

export interface BonePreview {
  /** The bone overlay after a release at the point. */
  bones: StagingSkeleton[];
  /** The bone tools' furniture after it (`null` when the tool has none). */
  furniture: StagingFurniture | null;
  /** Each skin element's stamp after it, by element id. */
  stamps: Map<string, string>;
  /** Each skinned skeleton's plane and D_i after it. */
  skeletons: SceneSkeleton[];
}

const rec = (v: unknown, at: string): Record<string, unknown> => {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) throw new TypeError(`${at}: not an object`);
  return v as Record<string, unknown>;
};

/** Reads a `scene_bone_preview` answer; throws `TypeError` naming the member it refuses (the scene answer's rules R12,
 *  R24, R27 for the members it shares). */
export function bonePreviewOf(v: unknown): BonePreview {
  const o = rec(v, 'bone preview');
  const skins = o['skins'];
  if (!Array.isArray(skins)) throw new TypeError('skins: not an array');
  const stamps = new Map<string, string>();
  skins.forEach((s, i) => {
    const x = rec(s, `skins/${String(i)}`);
    const id = x['elementId'];
    const stamp = x['stamp'];
    if (typeof id !== 'string' || id === '') throw new TypeError(`skins/${String(i)}/elementId: not an id`);
    if (typeof stamp !== 'string' || !/^[0-9a-f]{16}$/.test(stamp))
      throw new TypeError(`skins/${String(i)}/stamp: not 16 lower-case hexadecimal digits`);
    stamps.set(id, stamp);
  });
  return {
    bones: bonesOf(o['bones']),
    furniture: o['furniture'] === undefined ? null : furnitureOf(o['furniture'], false, true),
    stamps,
    skeletons: skeletonsOf(o['skeletons'] ?? [], true, 9) ?? [],
  };
}

/** Whether a scene press grabbed a bone (`{kind: "bone", part}`, the bone tools and the Scale tool on a bone). */
export function isBoneGrab(g: Record<string, unknown> | null): boolean {
  return g?.['kind'] === 'bone';
}

/** `scene` with the preview's bone overlay and furniture in place of the answer's (the answer's furniture kept when the
 *  preview has none). */
export function withBonePreview(scene: Scene, p: BonePreview | null): Scene {
  const st = scene.staging;
  if (!p || !st) return scene;
  return { ...scene, staging: { ...st, bones: p.bones, furniture: p.furniture ?? st.furniture } };
}
