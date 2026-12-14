// A bone tool's drag preview (M6 C6.3 fix pass; ruling F-131 item 1; design note 13 §11): `scene_bone_preview` runs the
// release's own commands as a dry run and answers, from the staged document, the Camera view's bone overlay and bone
// furniture (`staging.bones` and `staging.furniture`'s forms, §19.6), each skin element's stamp, and each skinned
// skeleton's plane and D_i (`skeletons`' form, §19.1). The view draws the overlay and furniture from it while the drag
// lasts; the canvas model redraws a held skin with its matrices only while the skin's stamp is the payload's. Design
// note 13 §12 (ruling F-145 item 1, C63B-R3L-02): the selection's boxes and union, and each selected skin's outline
// pose, are answered too, so a selected skin's box and outline follow the drag as its fill does.

import type { Scene, SceneSkeleton } from './scene';
import { orderedBox, skeletonsOf } from './scene';
import { bonesOf, furnitureOf, type StagingFurniture, type StagingSkeleton } from './sceneStaging';
import type { Box } from './selection';

export interface BonePreview {
  /** The bone overlay after a release at the point. */
  bones: StagingSkeleton[];
  /** The bone tools' furniture after it (`null` when the tool has none). */
  furniture: StagingFurniture | null;
  /** Each skin element's stamp after it, by element id. */
  stamps: Map<string, string>;
  /** Each skinned skeleton's plane and D_i after it. */
  skeletons: SceneSkeleton[];
  /** The selected elements' boxes after it (`overlays.selectionBoxes`' form), or `null` when the answer has none. */
  selectionBoxes: Box[] | null;
  /** Their union after it (`overlays.selectionUnion`), `null` when there is none. */
  selectionUnion: Box | null;
  /** Each selected skin's outline pose after it (§19.7's `skinOutline.pose`), by element id: given while its outline is
   *  shown (box highlighting and Show outline on selection). */
  outlines: Map<string, string>;
}

/** What a bone preview is asked at: the pointer's point and modifiers, and the stroke's view points since the press, so
 *  the kernel tells a click from a drag by the release's own rule (ruling F-137 item 4; design note 13 §11). */
export interface BoneAskAt {
  x: number;
  y: number;
  modifiers: string[];
  samples: [number, number][];
}

/** A move of a scene drag: the pointer's view point and the modifiers held. */
export interface BoneMove {
  x: number;
  y: number;
  modifiers: string[];
}

/**
 * What feeds a bone drag's preview (design note 13 §11; ruling F-137 items 3 and 4): the newest move of the press, asked
 * with the stroke's points so far whenever the press is known to be a bone drag (`ready`): at each move, and once when
 * the press answers, so a move made before the press answered is previewed without another move (C63B-R2S-03).
 */
export class BoneFeed {
  private last: BoneMove | null = null;

  constructor(
    private readonly ready: () => boolean,
    private readonly points: () => readonly (readonly [number, number])[],
    private readonly ask: (at: BoneAskAt) => void,
  ) {}

  /** A new press: no move yet. */
  press(): void {
    this.last = null;
  }

  /** A move: kept, and asked when the press is a bone drag. */
  move(m: BoneMove): void {
    this.last = m;
    this.flush();
  }

  /** The press answered: the newest move, if any, is asked now. */
  answered(): void {
    this.flush();
  }

  private flush(): void {
    if (this.last === null || !this.ready()) return;
    this.ask({ ...this.last, samples: this.points().map(([x, y]) => [x, y]) });
  }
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
  const outlines = new Map<string, string>();
  const os = o['outlines'] ?? [];
  if (!Array.isArray(os)) throw new TypeError('outlines: not an array');
  os.forEach((s, i) => {
    const x = rec(s, `outlines/${String(i)}`);
    const id = x['elementId'];
    const pose = x['pose'];
    if (typeof id !== 'string' || id === '')
      throw new TypeError(`outlines/${String(i)}/elementId: not an id`);
    if (typeof pose !== 'string' || !/^[0-9a-f]{16}$/.test(pose))
      throw new TypeError(`outlines/${String(i)}/pose: not 16 lower-case hexadecimal digits`);
    outlines.set(id, pose);
  });
  const boxes = o['selectionBoxes'];
  if (boxes !== undefined && !Array.isArray(boxes)) throw new TypeError('selectionBoxes: not an array');
  const union = o['selectionUnion'];
  return {
    bones: bonesOf(o['bones']),
    furniture: o['furniture'] === undefined ? null : furnitureOf(o['furniture'], false, true),
    stamps,
    skeletons: skeletonsOf(o['skeletons'] ?? [], true, 9) ?? [],
    selectionBoxes:
      boxes === undefined ? null : boxes.map((b, i) => orderedBox(b, `selectionBoxes/${String(i)}`)),
    selectionUnion: union == null ? null : orderedBox(union, 'selectionUnion'),
    outlines,
  };
}

/** Whether a scene press grabbed a bone (`{kind: "bone", part}`, the bone tools and the Scale tool on a bone). */
export function isBoneGrab(g: Record<string, unknown> | null): boolean {
  return g?.['kind'] === 'bone';
}

/** `scene` with the preview's bone overlay and furniture in place of the answer's (the answer's furniture kept when the
 *  preview has none), and the preview's selection boxes and union in place of the overlays' when it gives them (design
 *  note 13 §12). No preview: `scene` itself. */
export function withBonePreview(scene: Scene, p: BonePreview | null): Scene {
  const st = scene.staging;
  if (!p || !st) return scene;
  const o = scene.overlays;
  return {
    ...scene,
    staging: { ...st, bones: p.bones, furniture: p.furniture ?? st.furniture },
    ...(o && p.selectionBoxes
      ? { overlays: { ...o, selectionBoxes: p.selectionBoxes, selectionUnion: p.selectionUnion } }
      : {}),
  };
}
