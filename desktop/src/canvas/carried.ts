// What a held move of a selected node carries along (docs/canvas-format.md §25.8; M7 C7.3b, ruling G-58 condition 4): the
// elements under it, each by its own way on the screen, for what stands nearer to the camera goes further.

import { apply, compose, invert, type Affine } from './geometry';
import type { Scene } from './scene';
import type { Carried } from './sceneStaging';

/** A drag's preview: the map at the depth of what is moved, and who goes with it. */
export interface HeldPreview {
  transform: Affine;
  /** The moved elements themselves. */
  elements: ReadonlySet<string>;
  /** What they carry: how much nearer each stands than what it hangs from, and the frame's middle in the view. */
  carried?: { nearer: ReadonlyMap<string, number>; middle: readonly [number, number] } | null;
}

const kept = new WeakMap<readonly Carried[], { node: string | null; nearer: ReadonlyMap<string, number> }>();

/** The elements that `node` carries, or all that the selection does (`null`); null: none. */
export function carriedIn(
  scene: Scene | null,
  node: string | null,
): NonNullable<HeldPreview['carried']> | null {
  const camera = scene?.camera;
  const all = scene?.staging?.carried;
  if (!camera || !all) return null;
  // One map an answer and node: a drag asks for it with every frame.
  const was = kept.get(all);
  const nearer =
    was?.node === node
      ? was.nearer
      : new Map(
          all
            .filter((c) => node === null || c.nodeId === node)
            .flatMap((c) => c.elements.map((e) => [e.elementId, e.nearer] as const)),
        );
  if (was?.node !== node) kept.set(all, { node, nearer });
  if (nearer.size === 0) return null;
  return {
    nearer,
    middle: apply(camera.cameraToView, camera.size[0] / 2, camera.size[1] / 2),
  };
}

/** An element's own map under a preview, in view pixels; null when it stays. With `M` the frame's middle, what goes to
 *  `A(p - M) + M + t` at the moved node's depth goes to `A(p - M) + M + nearer * t`. */
export function heldWay(preview: HeldPreview | null, elementId: string | undefined): Affine | null {
  if (!preview || elementId === undefined) return null;
  const nearer = preview.carried?.nearer.get(elementId);
  if (nearer === undefined || !preview.carried)
    return preview.elements.has(elementId) ? preview.transform : null;
  const [a, b, c, d, e, f] = preview.transform;
  const [x, y] = preview.carried.middle;
  // Where the middle goes, less the middle, is `t`.
  const [tx, ty] = [a * x + c * y + e - x, b * x + d * y + f - y];
  return [a, b, c, d, e + (nearer - 1) * tx, f + (nearer - 1) * ty];
}

/** A shadow that goes along: its map is made in its own space, which the move takes with it, so it is the same map seen
 *  through the move. `way` is the copied element's, in camera output pixels. */
export function carriedCopy(
  preview: HeldPreview | null,
  effectId: string,
  way: Affine | null,
  map: Affine,
): Affine {
  const back = way && preview?.carried?.nearer.has(effectId) ? invert(way) : null;
  return way && back ? compose(way, compose(map, back)) : map;
}

/** A map of the view as one of the camera's output pixels; null without one or without a camera. */
export function inCamera(way: Affine | null, cameraToView: Affine | null): Affine | null {
  const back = way && cameraToView ? invert(cameraToView) : null;
  return way && cameraToView && back ? compose(back, compose(way, cameraToView)) : null;
}
