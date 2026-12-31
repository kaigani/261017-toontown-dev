// The scopes of a picture with effects, as both back ends draw them (docs/canvas-format.md §24; M7 C7.2b, design note
// reviews/M7-design-effects-window.md §7.3): how large each scope's image is, how many are held at once, which passes a
// blur takes, and the order of the images while the tree is walked. The GPU work itself is the back end's
// (`ScopeDevice`). The reference is the final renderer, crates/render/src/scope.rs.

import type { Affine } from './geometry';
import type { ScopePart } from './layers';
import type { DrawColour, SceneDraw, ScopeDraw } from './sceneDraws';

/** The most bytes of images the scopes of one frame may take in a view (note §7.4). */
export const MAX_SCOPE_BYTES = 256 * 1024 * 1024;
/** The most reads of one blur pass. */
export const MAX_READS = 64;
/** Images are sized in steps of this many pixels, so a zoom does not make new ones at each step. */
const IMAGE_STEP = 64;

/** One pass of a blur; lengths in pixels of the image it reads. */
export type BlurPass =
  /** The image at half its size. */
  | { kind: 'reduce' }
  /** A box along x or y: `core` whole pixels on each side of the centre, one more on each side at weight `end`. */
  | { kind: 'box'; axis: 0 | 1; core: number; end: number }
  /** Samples at `-reach..reach` steps of (dx, dy), x right and y down, the two outermost at weight `end`. */
  | { kind: 'line'; dx: number; dy: number; reach: number; end: number };

export interface BlurPlan {
  passes: BlurPass[];
  /** How often the image was halved: the passes after `reduce` are in its pixels. */
  halvings: number;
  /** How far a colour travels along x and y, in view device pixels. */
  reach: [number, number];
}

const NO_BLUR: BlurPlan = { passes: [], halvings: 0, reach: [0, 0] };

/** The renderer's boxes (`Kernel::boxes`): three passes on each axis with the variance of a Gaussian of radius / 3. */
export function boxOf(radius: number): { core: number; end: number } {
  const want = ((radius / 3) * (radius / 3)) / 3;
  let core = 0;
  while (((core + 1) * (core + 2)) / 3 <= want) core += 1;
  const next = core + 1;
  const spread = (core * next * (2 * core + 1)) / 3;
  const end = (want * (2 * core + 1) - spread) / (2 * (next * next - want));
  return { core, end: Math.floor(Math.min(256, Math.max(0, end * 256 + 0.5))) / 256 };
}

/** A blur in all directions at `radius` view device pixels. A kernel wider than a pass can read runs on an image halved
 *  as often as needed; the halving and the enlarging spread by N²/4 pixels² on each axis, taken off the kernel. */
function around(radius: number): BlurPlan {
  let halvings = 0;
  let r = radius;
  for (;;) {
    const { core, end } = boxOf(r);
    if (core + 3 <= MAX_READS) {
      if (core === 0 && end === 0) return NO_BLUR;
      const n = 2 ** halvings;
      const reach = 3 * (core + (end > 0 ? 1 : 0)) * n + (halvings > 0 ? 2 * n : 0);
      const box = (axis: 0 | 1): BlurPass => ({ kind: 'box', axis, core, end });
      return {
        passes: [
          ...Array.from({ length: halvings }, (): BlurPass => ({ kind: 'reduce' })),
          ...([0, 0, 0, 1, 1, 1] as const).map(box),
        ],
        halvings,
        reach: [reach, reach],
      };
    }
    halvings += 1;
    r = Math.sqrt((radius / 2 ** halvings) ** 2 - 9 / 4);
  }
}

/** A blur along (dx, dy), a unit vector: a box of `length` pixels centred on the pixel, sampled at unit steps
 *  (`Kernel::line`). A line longer than a pass can read is a short one, spread by a second pass. */
function along(length: number, dx: number, dy: number): BlurPlan {
  if (length <= 1) return NO_BLUR;
  const box = (n: number): BlurPass => {
    const half = (n - 1) / 2;
    const whole = Math.floor(half);
    return { kind: 'line', dx, dy, reach: whole + 1, end: half - whole };
  };
  const most = MAX_READS - 2;
  const spans = Math.ceil(length / most);
  // An odd number of spans, so the middle one is centred on the pixel.
  const m = spans % 2 === 0 ? spans + 1 : spans;
  const passes: BlurPass[] = m === 1 ? [box(length)] : [box(length / m)];
  if (m > 1)
    passes.push({ kind: 'line', dx: (dx * length) / m, dy: (dy * length) / m, reach: (m - 1) / 2, end: 1 });
  const half = length / 2 + passes.length;
  return {
    passes,
    halvings: 0,
    reach: [Math.ceil(Math.abs(dx) * half) + 1, Math.ceil(Math.abs(dy) * half) + 1],
  };
}

/** A blur scope's passes in a view: its radius and angle are the camera output's; `toDevice` maps that to view device
 *  pixels. */
export function blurPlan(radius: number, angle: number | null, toDevice: Affine): BlurPlan {
  const [a, b, c, d] = toDevice;
  if (radius <= 0) return NO_BLUR;
  if (angle === null) return around(radius * Math.sqrt(Math.abs(a * d - b * c)));
  const t = (angle * Math.PI) / 180;
  const [x, y] = [Math.cos(t), -Math.sin(t)];
  const [vx, vy] = [a * x + c * y, b * x + d * y];
  const scale = Math.hypot(vx, vy);
  return scale > 0 ? along(radius * scale, vx / scale, vy / scale) : NO_BLUR;
}

/** The part of the picture a scope's image holds: the view, larger by `margin` device pixels on each side. */
export interface Region {
  margin: [number, number];
  w: number;
  h: number;
}

export interface ScopesPlan {
  of: ReadonlyMap<ScopeDraw, { region: Region; blur: BlurPlan | null }>;
  /** The most images held at once, and the size that fits each of them. */
  images: number;
  capacity: [number, number];
  /** The images' bytes, and what the group's target grows by for the widest of them (`groupPixel` bytes a pixel). */
  bytes: number;
}

/** What the scopes of `draws` need in a view of `w` × `h` device pixels. */
export function planScopes(
  draws: readonly SceneDraw[],
  toDevice: Affine,
  w: number,
  h: number,
  groupPixel: number,
): ScopesPlan {
  const of = new Map<ScopeDraw, { region: Region; blur: BlurPlan | null }>();
  let images = 0;
  const widest: [number, number] = [w, h];
  const walk = (list: readonly SceneDraw[], outer: [number, number], held: number) => {
    for (const d of list) {
      if (d.kind === 'particles' || d.kind === 'entry' || d.kind === 'stand') continue;
      const blur = d.kind === 'blur' ? blurPlan(d.radius, d.angle, toDevice) : null;
      const margin: [number, number] = blur
        ? [outer[0] + blur.reach[0], outer[1] + blur.reach[1]]
        : [outer[0], outer[1]];
      const region = { margin, w: w + 2 * margin[0], h: h + 2 * margin[1] };
      of.set(d, { region, blur });
      widest[0] = Math.max(widest[0], region.w);
      widest[1] = Math.max(widest[1], region.h);
      let now = held;
      if (d.kind === 'clip') {
        now += 1;
        images = Math.max(images, now);
        walk(d.mask, margin, now);
      }
      now += 1;
      // A blur's passes read one image and write another.
      images = Math.max(images, now + (blur && blur.passes.length > 0 ? 1 : 0));
      walk(d.draws, margin, now);
    }
  };
  walk(draws, [0, 0], 0);
  const round = (n: number) => Math.ceil(n / IMAGE_STEP) * IMAGE_STEP;
  const capacity: [number, number] = images === 0 ? [w, h] : [round(widest[0]), round(widest[1])];
  return { of, images, capacity, bytes: imageBytes(images, capacity, w, h, groupPixel) };
}

function imageBytes(
  images: number,
  [cw, ch]: readonly [number, number],
  w: number,
  h: number,
  groupPixel: number,
): number {
  return images * cw * ch * 4 + Math.max(0, cw * ch - w * h) * groupPixel;
}

/**
 * The plan with the images that are there already (`held`, their size) where they serve: large enough, at most twice the
 * pixels it asks for, and under `most` bytes in all. A slider on a blur's radius asks for another size at every few
 * moves, and new images cost a WebGPU view the frames until its device has answered: 69 redraws in 6 s, of 341.
 */
export function keepImages(
  plan: ScopesPlan,
  held: readonly [number, number],
  w: number,
  h: number,
  groupPixel: number,
  most: number,
): ScopesPlan {
  const [cw, ch] = plan.capacity;
  if (plan.images === 0 || held[0] < cw || held[1] < ch || held[0] * held[1] > 2 * cw * ch) return plan;
  const capacity: [number, number] = [held[0], held[1]];
  const bytes = imageBytes(plan.images, capacity, w, h, groupPixel);
  return bytes < most ? { ...plan, capacity, bytes } : plan;
}

/** What a finished image is put through on its way onto what is below it. */
export type ScopeOp<I> =
  | { kind: 'plain' }
  | { kind: 'clip'; mask: I; inverted: boolean }
  | { kind: 'flatten'; colour: DrawColour }
  | { kind: 'silhouette'; rgb: [number, number, number]; opacity: number };

/** The GPU work of the scopes. `I` is one of its images. */
export interface ScopeDevice<I> {
  /** A clear image of the plan's capacity. */
  take(): I;
  give(image: I): void;
  /** The drawings that follow go into `image`'s region, or into the picture itself (null). */
  target(image: I | null, region: Region | null): void;
  /** Runs a blur's passes over `image`; answers the image that holds the result, the other one given back. */
  blur(image: I, region: Region, plan: BlurPlan): I;
  /** Draws `image` through `op` over the target. A target pixel reads the image at (pixel + shift) / 2^halvings. */
  over(image: I, op: ScopeOp<I>, shift: [number, number], halvings: number): void;
}

/** The images that are open while the tree is walked. */
export class ScopeStack<I> {
  private readonly open: { image: I; region: Region }[] = [];
  private readonly masks: I[] = [];
  constructor(
    private readonly device: ScopeDevice<I>,
    private readonly plan: ScopesPlan,
  ) {}

  /** The innermost open image's region; null: the picture itself. */
  region(): Region | null {
    return this.open.at(-1)?.region ?? null;
  }

  /** Where drawings go now. */
  bind(): void {
    const top = this.open.at(-1);
    this.device.target(top?.image ?? null, top?.region ?? null);
  }

  begin(scope: ScopeDraw): void {
    const region = this.plan.of.get(scope)?.region;
    if (!region) return;
    const image = this.device.take();
    this.open.push({ image, region });
    this.device.target(image, region);
  }

  end(scope: ScopeDraw, part: ScopePart): void {
    const made = this.open.pop();
    if (!made) return;
    if (part === 'mask') {
      this.masks.push(made.image);
      return;
    }
    const outer = this.open.at(-1);
    const blur = this.plan.of.get(scope)?.blur ?? null;
    const image =
      blur && blur.passes.length > 0 ? this.device.blur(made.image, made.region, blur) : made.image;
    const mask = scope.kind === 'clip' ? this.masks.pop() : undefined;
    this.device.target(outer?.image ?? null, outer?.region ?? null);
    const [mx, my] = outer?.region.margin ?? [0, 0];
    this.device.over(
      image,
      scope.kind === 'clip' && mask !== undefined
        ? { kind: 'clip', mask, inverted: scope.inverted }
        : scope.kind === 'flatten'
          ? { kind: 'flatten', colour: scope.colour }
          : scope.kind === 'shadowPass'
            ? { kind: 'silhouette', rgb: scope.rgb, opacity: scope.opacity }
            : { kind: 'plain' },
      [made.region.margin[0] - mx, made.region.margin[1] - my],
      blur?.halvings ?? 0,
    );
    this.device.give(image);
    if (mask !== undefined) this.device.give(mask);
  }
}
