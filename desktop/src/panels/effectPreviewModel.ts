// The Effect preview panel's words and answers (06 §5.2; M7 C7.3b, design note reviews/M7-design-particles-window.md
// §8). The settings, the job and the cache are the kernel's; the kept pixels come from the host read `preview_picture`
// (docs/canvas-format.md §25.9). Pure.

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});
const num = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? v : 0);
const text = (v: unknown): string | null => (typeof v === 'string' ? v : null);

export const SIZES = [
  ['quarter', 'Quarter'],
  ['half', 'Half'],
  ['full', 'Full'],
] as const;
export type PreviewSize = (typeof SIZES)[number][0];

export const RANGES = [
  ['single', 'Current frame'],
  ['playbackRange', 'Playback range'],
  ['fromCurrent', 'From current frame'],
] as const;

/** `fx.preview.options.get`. */
export interface PreviewOptions {
  readonly size: PreviewSize;
  readonly followCurrentFrame: boolean;
  readonly defaultRange: string;
}

export function parsePreviewOptions(v: unknown): PreviewOptions | null {
  const o = obj(v);
  const size = SIZES.find(([id]) => id === o['size'])?.[0];
  const defaultRange = text(o['defaultRange']);
  if (!size || !defaultRange || typeof o['followCurrentFrame'] !== 'boolean') return null;
  return { size, followCurrentFrame: o['followCurrentFrame'], defaultRange };
}

/** `fx.preview.status.get`, what the panel shows of it. */
export interface PreviewStatus {
  /** The job that renders now, whoever started it. */
  readonly job: { readonly id: string; readonly step: string; readonly progress: number } | null;
  /** A job that was stopped, by anyone, has not ended yet. */
  readonly stopping: boolean;
  readonly usedMB: number;
  readonly usedPercent: number;
  /** Each size in pixels, of the scene's camera. A size with none cannot be rendered. */
  readonly pixels: ReadonlyMap<string, string>;
}

export function parsePreviewStatus(v: unknown): PreviewStatus {
  const o = obj(v);
  const id = text(o['jobId']);
  const sizes = Array.isArray(o['sizes']) ? o['sizes'].map(obj) : [];
  return {
    job:
      o['rendering'] === true && id !== null
        ? { id, step: text(o['step']) ?? '', progress: Math.min(Math.max(num(o['progress']), 0), 1) }
        : null,
    stopping: o['stopping'] === true,
    usedMB: num(o['cacheUsedMB']),
    usedPercent: num(o['usedPercent']),
    pixels: new Map(
      sizes.map((s) => [String(s['size']), `${String(num(s['width']))} x ${String(num(s['height']))}`]),
    ),
  };
}

export const sizeText = (label: string, pixels: string | undefined): string =>
  pixels ? `${label} (${pixels})` : label;

/** "Frame 12 of 96": the job's own words for what it does. */
export const stepText = (step: string): string =>
  step ? `${step.charAt(0).toUpperCase()}${step.slice(1)}` : 'Starting';

/** A kept frame, or (no pixels) that none is kept of it in this size. */
export interface PreviewPicture {
  readonly frame: number;
  readonly width: number;
  readonly height: number;
  /** RGBA, not premultiplied. */
  readonly rgba: Uint8ClampedArray<ArrayBuffer> | null;
}

const HEADER = 40;
const STRAIGHT = 1;
const NONE_KEPT = 2;

/** Decodes a `preview_picture` answer (TTPX with its flags, §25.9). Throws `TypeError` naming what it refuses. */
export function decodePreviewPicture(payload: ArrayBuffer): PreviewPicture {
  const v = new DataView(payload);
  if (payload.byteLength < HEADER || v.getUint32(0, false) !== 0x54545058) throw new TypeError('TTPX: magic');
  if (v.getUint32(4, true) !== 1) throw new TypeError('TTPX: version');
  const [frame, width, height, flags] = [24, 28, 32, 36].map((at) => v.getUint32(at, true)) as [
    number,
    number,
    number,
    number,
  ];
  if (flags !== STRAIGHT && flags !== NONE_KEPT) throw new TypeError('TTPX: flags');
  const pixels = flags === STRAIGHT ? width * height * 4 : 0;
  if (width < 1 || height < 1 || payload.byteLength !== HEADER + pixels) throw new TypeError('TTPX: size');
  return {
    frame,
    width,
    height,
    rgba: flags === STRAIGHT ? new Uint8ClampedArray(payload, HEADER) : null,
  };
}

/** Whether a `fx.preview.invalidated` notice takes a frame away. */
export function takesAway(payload: unknown, frame: number): boolean {
  const frames = obj(payload)['frames'];
  return !Array.isArray(frames) || frames.includes(frame);
}
