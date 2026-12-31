// The textures of one canvas (M7 design note 3 §6.1; docs/canvas-format.md §23): which images the resident drawings
// use, handed to the back end, and dropped with the last drawing that uses them. Until an image arrives, or when it is
// refused, its meshes draw its mean colour.
//
// The bound (ruling G-34 item 4): what the device holds, an old texture until its replacement is in included, and what
// is asked for stay within `TEXTURE_BOUND` together. The images in use share it: while their full sizes come to more
// than the share (three quarters of the bound), the largest is asked for at half its side, so the bound takes detail
// and never the picture. The last quarter is the room in which an image is replaced while its old texture is still
// drawn. A change of the images in use, or of the preferred side, shares the bound again: smaller ones are asked for
// first, then what the room they leave is for. An image refused or not read keeps the texture it has, and is asked for
// again at the next upload that uses it.
import { decodeImage, type TexturePixels } from './fillPaint';
import type { DecodedDrawing } from './format';
import type { ResidentSink } from './model';
import type { BlockPlaces, SpriteSheet } from './particles';

/** The most bytes of textures one canvas holds. */
export const TEXTURE_BOUND = 256 * 1024 * 1024;

export interface TextureTarget extends ResidentSink {
  /** The longest side the device takes. */
  readonly maxImageSide: number;
  setImage(id: string, image: TexturePixels | null): void;
}

interface Sized {
  readonly side: number;
  readonly bytes: number;
}

interface Use {
  readonly keys: Set<string>;
  readonly width: number;
  readonly height: number;
  /** The texture the device holds. */
  held: Sized | null;
  /** The answer it waits for. */
  asked: Sized | null;
  /** The last load failed: it stays as it is until an upload uses the image again. */
  failed: boolean;
  /** The side its share of the bound gives it. */
  share: Sized;
}

const sized = (u: { width: number; height: number }, side: number): Sized => {
  const k = Math.min(1, side / Math.max(u.width, u.height));
  return { side, bytes: Math.max(1, Math.round(u.width * k)) * Math.max(1, Math.round(u.height * k)) * 4 };
};

export class TextureCache implements ResidentSink {
  private readonly uses = new Map<string, Use>();
  private readonly byKey = new Map<string, readonly string[]>();
  /** `display.bitmapPreviewMaxSize`: the longest side a person wants previewed, 0 for the image's own. */
  private preferred = 0;

  constructor(
    private readonly target: TextureTarget,
    private readonly load: (image: string, maxSide: number) => Promise<ArrayBuffer>,
    /** An image arrived: the drawings that use it draw again. */
    private readonly changed: () => void,
    private readonly bound = TEXTURE_BOUND,
  ) {}

  /** Bytes the device holds now, and bytes asked for. */
  get bytes(): number {
    let sum = 0;
    for (const u of this.uses.values()) sum += (u.held?.bytes ?? 0) + (u.asked?.bytes ?? 0);
    return sum;
  }

  upload(key: string, drawing: DecodedDrawing): void {
    this.target.upload(key, drawing);
    const images = new Map<string, { width: number; height: number }>();
    for (const r of drawing.records) if (r.kind === 'texture') images.set(r.imageId, r);
    const before = this.byKey.get(key) ?? [];
    // The new ones first: an image the last revision also used stays resident.
    for (const [image, r] of images) this.use(image, key, r);
    for (const image of before) if (!images.has(image)) this.release(image, key);
    if (images.size > 0) this.byKey.set(key, [...images.keys()]);
    else this.byKey.delete(key);
    if (images.size > 0 || before.length > 0) this.settle();
  }

  drop(key: string): void {
    this.target.drop(key);
    const before = this.byKey.get(key) ?? [];
    for (const image of before) this.release(image, key);
    this.byKey.delete(key);
    if (before.length > 0) this.settle();
  }

  deform(key: string, positions: Float32Array): void {
    this.target.deform?.(key, positions);
  }

  setPlaces(stamp: string, places: BlockPlaces | null): void {
    this.target.setPlaces?.(stamp, places);
  }

  setSheet(sprites: string, sheet: SpriteSheet | null): boolean | Promise<boolean> {
    return this.target.setSheet?.(sprites, sheet) ?? true;
  }

  /** `display.bitmapPreviewMaxSize` changed: the images whose side it changes are asked for again. */
  setPreferred(side: number): void {
    if (side === this.preferred) return;
    this.preferred = side;
    this.settle();
  }

  private use(image: string, key: string, r: { width: number; height: number }): void {
    const known = this.uses.get(image);
    if (known) {
      known.keys.add(key);
      known.failed = false;
      return;
    }
    const { width, height } = r;
    this.uses.set(image, {
      keys: new Set([key]),
      width,
      height,
      held: null,
      asked: null,
      failed: false,
      share: { side: 0, bytes: 0 },
    });
  }

  private release(image: string, key: string): void {
    const u = this.uses.get(image);
    if (!u) return;
    u.keys.delete(key);
    if (u.keys.size > 0) return;
    this.uses.delete(image);
    this.target.setImage(image, null);
  }

  /** Shares the bound among the images in use, then asks for what is not at its share. */
  private settle(): void {
    this.divide();
    this.pump();
  }

  /** Each image's share: its own size, as the device and the preference take it, the largest halved (the last one used
   *  among equals) until all of them fit in three quarters of the bound. An image whose load failed keeps what it has. */
  private divide(): void {
    const room = Math.floor(this.bound * 0.75);
    const wanted = this.preferred > 0 ? this.preferred : Infinity;
    const free: Use[] = [];
    let sum = 0;
    for (const u of this.uses.values()) {
      if (u.failed) u.share = u.held ?? { side: 0, bytes: 0 };
      else {
        u.share = sized(
          u,
          Math.max(1, Math.min(Math.max(u.width, u.height), this.target.maxImageSide, wanted)),
        );
        free.push(u);
      }
      sum += u.share.bytes;
    }
    while (sum > room) {
      let largest: Use | null = null;
      for (const u of free)
        if (u.share.side > 1 && (largest === null || u.share.bytes >= largest.share.bytes)) largest = u;
      if (largest === null) return;
      const half = sized(largest, Math.floor(largest.share.side / 2));
      sum += half.bytes - largest.share.bytes;
      largest.share = half;
    }
  }

  /** Asks for every image that is not at its share, as far as the bound has room: the ones that get smaller first, since
   *  their room is for the others. The rest wait for an answer. */
  private pump(): void {
    const smaller: [string, Use][] = [];
    const other: [string, Use][] = [];
    let total = 0;
    let waiting = false;
    for (const [image, u] of this.uses) {
      // An answer for another side than the share is no longer wanted.
      if (u.asked !== null && (u.failed || u.asked.side !== u.share.side)) u.asked = null;
      total += (u.held?.bytes ?? 0) + (u.asked?.bytes ?? 0);
      const less = u.held !== null && u.share.bytes < u.held.bytes;
      if (u.asked !== null) waiting ||= less;
      else if (!u.failed && u.held?.side !== u.share.side) (less ? smaller : other).push([image, u]);
    }
    const askAll = (list: readonly [string, Use][]) => {
      let left: [string, Use] | null = null;
      for (const [image, u] of list) {
        if (total + u.share.bytes > this.bound) left ??= [image, u];
        else {
          total += u.share.bytes;
          this.ask(image, u);
        }
      }
      // Nothing is on its way that would leave room (an image over a quarter of the bound, after a change of the
      // preference): the first one's old texture goes before its new one comes.
      if (left === null || [...this.uses.values()].some((u) => u.asked !== null)) return;
      const [image, u] = left;
      this.target.setImage(image, null);
      u.held = null;
      this.ask(image, u);
    };
    askAll(smaller);
    if (smaller.length === 0 && !waiting) askAll(other);
  }

  private ask(image: string, u: Use): void {
    const asked = u.share;
    u.asked = asked;
    void this.load(image, asked.side)
      .then((answer) => {
        // Dropped, or asked for at another side, meanwhile.
        if (this.uses.get(image) !== u || u.asked !== asked) return;
        const pixels = decodeImage(answer);
        u.asked = null;
        u.held = { side: asked.side, bytes: pixels.rgba.byteLength };
        this.target.setImage(image, pixels);
        this.changed();
        this.pump();
      })
      .catch(() => {
        if (this.uses.get(image) !== u || u.asked !== asked) return;
        // It keeps the texture it has, and the others share the rest.
        u.asked = null;
        u.failed = true;
        this.settle();
      });
  }
}
