// The textures of one canvas (M7 design note 3 §6.1; docs/canvas-format.md §23): which images the resident drawings
// use, asked for once each, handed to the back end, and dropped with the last drawing that uses them. All of them
// together stay within `TEXTURE_BOUND`: an image that would pass it is asked for at half the side until it fits, so the
// bound takes detail and never the picture. Until an image arrives, or when it is refused, its meshes draw its mean
// colour.
import { decodeImage, type TexturePixels } from './fillPaint';
import type { DecodedDrawing } from './format';
import type { ResidentSink } from './model';

/** The most bytes of textures one canvas holds. */
export const TEXTURE_BOUND = 256 * 1024 * 1024;

export interface TextureTarget extends ResidentSink {
  /** The longest side the device takes. */
  readonly maxImageSide: number;
  setImage(id: string, image: TexturePixels | null): void;
}

interface Use {
  readonly keys: Set<string>;
  readonly width: number;
  readonly height: number;
  /** Bytes reserved for it at the side it was asked for. */
  bytes: number;
  side: number;
}

const bytesAt = (width: number, height: number, side: number) => {
  const k = Math.min(1, side / Math.max(width, height));
  return Math.max(1, Math.round(width * k)) * Math.max(1, Math.round(height * k)) * 4;
};

export class TextureCache implements ResidentSink {
  private readonly uses = new Map<string, Use>();
  private readonly byKey = new Map<string, readonly string[]>();
  private held = 0;
  /** `display.bitmapPreviewMaxSize`: the longest side a person wants previewed, 0 for the image's own. */
  private preferred = 0;

  constructor(
    private readonly target: TextureTarget,
    private readonly load: (image: string, maxSide: number) => Promise<ArrayBuffer>,
    /** An image arrived: the drawings that use it draw again. */
    private readonly changed: () => void,
    private readonly bound = TEXTURE_BOUND,
  ) {}

  /** Bytes reserved now. */
  get bytes(): number {
    return this.held;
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
  }

  drop(key: string): void {
    this.target.drop(key);
    for (const image of this.byKey.get(key) ?? []) this.release(image, key);
    this.byKey.delete(key);
  }

  deform(key: string, positions: Float32Array): void {
    this.target.deform?.(key, positions);
  }

  /** `display.bitmapPreviewMaxSize` changed: the images whose side it changes are asked for again. */
  setPreferred(side: number): void {
    if (side === this.preferred) return;
    this.preferred = side;
    for (const [image, u] of this.uses) {
      this.held -= u.bytes;
      const was = u.side;
      this.reserve(u);
      if (u.side !== was) this.ask(image, u);
    }
  }

  private use(image: string, key: string, r: { width: number; height: number }): void {
    const known = this.uses.get(image);
    if (known) {
      known.keys.add(key);
      return;
    }
    const u: Use = { keys: new Set([key]), width: r.width, height: r.height, bytes: 0, side: 0 };
    this.uses.set(image, u);
    this.reserve(u);
    this.ask(image, u);
  }

  private release(image: string, key: string): void {
    const u = this.uses.get(image);
    if (!u) return;
    u.keys.delete(key);
    if (u.keys.size > 0) return;
    this.held -= u.bytes;
    this.uses.delete(image);
    this.target.setImage(image, null);
  }

  /** The side `u` is asked for, and its bytes added to what is held. */
  private reserve(u: Use): void {
    const wanted = this.preferred > 0 ? this.preferred : Infinity;
    let side = Math.max(1, Math.min(Math.max(u.width, u.height), this.target.maxImageSide, wanted));
    while (side > 1 && this.held + bytesAt(u.width, u.height, side) > this.bound) side = Math.floor(side / 2);
    u.side = side;
    u.bytes = bytesAt(u.width, u.height, side);
    this.held += u.bytes;
  }

  private ask(image: string, u: Use): void {
    const side = u.side;
    void this.load(image, side)
      .then((answer) => {
        // Dropped, or asked for at another side, meanwhile.
        if (this.uses.get(image) !== u || u.side !== side) return;
        this.target.setImage(image, decodeImage(answer));
        this.changed();
      })
      .catch(() => undefined);
  }
}
