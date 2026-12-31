// The sound element editor's two canvases (07 §9.2, §9.3; M8 design note 6 §3, §4): pure functions of the panel's
// model and geometry, drawing only what is in view. The current-sound panel shows the playback pointer (07 §9.3).
import { drawWave, type AssetWave, type Waveforms } from '../sound/waveforms';
import type { Ctx2D } from '../timeline/draw';
import {
  ELEMENT,
  envelopeAt,
  frameAt,
  frameLeft,
  framePx,
  levelY,
  secondPx,
  SOURCE,
  timeX,
  type ElementGhost,
  type FrameAxis,
  type SourceAxis,
  type SourceGhost,
} from './gesture';
import type { EditorPlacement, EnvelopePoint } from './model';

const C = {
  background: '#262626',
  ruler: '#333333',
  tick: 'rgba(220, 220, 220, 0.5)',
  text: '#e6e6e6',
  bar: 'rgba(110, 170, 140, 0.85)',
  selected: 'rgba(80, 140, 255, 0.95)',
  current: 'rgba(220, 60, 60, 0.95)',
  ghost: 'rgba(255, 255, 255, 0.9)',
  band: 'rgba(110, 170, 140, 0.35)',
  trimmed: 'rgba(110, 170, 140, 0.12)',
  handle: 'rgba(230, 230, 230, 0.9)',
  envelope: 'rgba(255, 200, 60, 0.95)',
  wave: 'rgba(0, 0, 0, 0.55)',
  waveTrimmed: 'rgba(0, 0, 0, 0.3)',
};

/** The frame ruler's label step: every frame at 16 px and above, else a round step of at least 40 px. */
function labelStep(px: number): number {
  for (const s of [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000]) if (s * px >= 40) return s;
  return 1000;
}

export interface ElementModel {
  readonly placements: readonly EditorPlacement[];
  readonly selectedId: string | null;
  readonly currentFrame: number;
  readonly ghost: ElementGhost | null;
  /** The mouth letters of each placement with a track, by placement id (07 §9.2's lip-sync strip). */
  readonly mouths?: ReadonlyMap<string, string>;
  /** Each placement's waveform (M8 C8.1b: the working copy's mix, `sound.waveform.get`), by placement id. */
  readonly waveforms?: Waveforms;
}

/** The element panel: the ruler, the bars with their start and stop frames, the ghost, the current-frame indicator. */
export function drawElement(ctx: Ctx2D, m: ElementModel, a: FrameAxis, width: number, height: number): void {
  const px = framePx(a.zoom);
  ctx.fillStyle = C.background;
  ctx.fillRect(0, 0, width, height);
  ctx.fillStyle = C.ruler;
  ctx.fillRect(0, 0, width, ELEMENT.ruler);
  ctx.font = '11px sans-serif';
  ctx.textBaseline = 'middle';
  const first = frameAt(a, 0);
  const last = frameAt(a, width);
  const step = labelStep(px);
  for (let f = first - ((first - 1) % step); f <= last; f += step) {
    const x = frameLeft(a, f);
    ctx.fillStyle = C.tick;
    ctx.fillRect(x, ELEMENT.ruler - 5, 1, 5);
    ctx.fillStyle = C.text;
    ctx.fillText(String(f), x + 2, ELEMENT.ruler / 2);
  }
  for (const p of m.placements) {
    const left = frameLeft(a, p.startFrame);
    const right = frameLeft(a, p.stopFrame + 1);
    if (right < 0 || left > width) continue;
    ctx.fillStyle = C.bar;
    ctx.fillRect(left, ELEMENT.barTop, right - left - 1, ELEMENT.barHeight);
    const wave = m.waveforms?.get(p.id);
    if (wave) {
      drawWave(
        ctx,
        wave,
        Math.max(p.startFrame, first),
        Math.min(p.stopFrame, last),
        (f) => frameLeft(a, f),
        px,
        ELEMENT.barTop,
        ELEMENT.barHeight,
        C.wave,
      );
    }
    if (p.id === m.selectedId) {
      ctx.strokeStyle = C.selected;
      ctx.lineWidth = 2;
      ctx.strokeRect(left + 1, ELEMENT.barTop + 1, right - left - 3, ELEMENT.barHeight - 2);
    }
    ctx.fillStyle = C.text;
    // Each placement labelled with its start and stop frames (07 §9.2).
    ctx.fillText(
      `${String(p.startFrame)}–${String(p.stopFrame)}`,
      left + 4,
      ELEMENT.barTop + ELEMENT.barHeight / 2,
    );
    const letters = m.mouths?.get(p.id);
    if (letters && px >= 8) {
      for (let i = 0; i < letters.length; i++) {
        ctx.fillText(
          letters[i] ?? '',
          frameLeft(a, p.startFrame + i) + 2,
          ELEMENT.barTop + ELEMENT.barHeight + ELEMENT.strip / 2 + 2,
        );
      }
    }
  }
  if (m.ghost) {
    ctx.strokeStyle = C.ghost;
    ctx.lineWidth = 1;
    const left = frameLeft(a, m.ghost.from);
    ctx.strokeRect(
      left + 0.5,
      ELEMENT.barTop + 0.5,
      frameLeft(a, m.ghost.to + 1) - left - 2,
      ELEMENT.barHeight - 1,
    );
  }
  const x = frameLeft(a, m.currentFrame) + px / 2;
  ctx.fillStyle = C.current;
  ctx.fillRect(x - 0.5, 0, 1, height);
}

export interface SourceModel {
  readonly placement: EditorPlacement | null;
  readonly ghost: SourceGhost | null;
  /** The source's duration when known (design note 1); else the axis runs to the out-point. */
  readonly duration: number | null;
  /** The playback pointer, source seconds (07 §9.3: "shows the playing position"); null: not shown. */
  readonly pointer?: number | null;
  /** The source's waveform in seconds (M8 C8.1b), its trimmed head and tail lighter than the kept part. */
  readonly wave?: AssetWave | null;
}

/** The seconds ruler's label step: at least 60 px apart. */
function secondStep(px: number): number {
  for (const s of [0.1, 0.25, 0.5, 1, 2, 5, 10, 30, 60]) if (s * px >= 60) return s;
  return 60;
}

function envelopePath(
  ctx: Ctx2D,
  a: SourceAxis,
  points: readonly EnvelopePoint[],
  from: number,
  to: number,
): void {
  ctx.beginPath();
  ctx.moveTo(timeX(a, from), levelY(a, envelopeAt(points, from)));
  for (const p of points) if (p.time > from && p.time < to) ctx.lineTo(timeX(a, p.time), levelY(a, p.left));
  ctx.lineTo(timeX(a, to), levelY(a, envelopeAt(points, to)));
  ctx.stroke();
}

/** The current-sound panel: the seconds ruler, the kept range's band with its handles, the envelope and its points. */
export function drawSource(ctx: Ctx2D, m: SourceModel, a: SourceAxis, width: number): void {
  const px = secondPx(a.zoom);
  ctx.fillStyle = C.background;
  ctx.fillRect(0, 0, width, a.height);
  ctx.fillStyle = C.ruler;
  ctx.fillRect(0, 0, width, SOURCE.ruler);
  ctx.font = '11px sans-serif';
  ctx.textBaseline = 'middle';
  const p = m.placement;
  const end = Math.max(m.duration ?? 0, p?.outPoint ?? 0, width / px);
  const step = secondStep(px);
  for (let t = 0; t <= end; t += step) {
    const x = timeX(a, t);
    if (x < -40 || x > width) continue;
    ctx.fillStyle = C.tick;
    ctx.fillRect(x, SOURCE.ruler - 5, 1, 5);
    ctx.fillStyle = C.text;
    ctx.fillText(`${(Math.round(t * 100) / 100).toString()} s`, x + 2, SOURCE.ruler / 2);
  }
  if (!p) return;
  const inPoint = m.ghost?.inPoint ?? p.inPoint;
  const outPoint = m.ghost?.outPoint ?? p.outPoint;
  const top = SOURCE.ruler;
  const h = a.height - top;
  // The trimmed head and tail, then the kept range (07 §9.3: visually distinguished); the kept range marked on the
  // ruler too.
  if (m.duration !== null) {
    ctx.fillStyle = C.trimmed;
    ctx.fillRect(timeX(a, 0), top, timeX(a, m.duration) - timeX(a, 0), h);
  }
  ctx.fillStyle = C.band;
  ctx.fillRect(timeX(a, inPoint), top, timeX(a, outPoint) - timeX(a, inPoint), h);
  const w = m.wave;
  if (w && w.frames.length > 0) {
    // Bucket n starts at (n - 1) * bucket seconds; the buckets before the in-point and after the out-point are the
    // trimmed head and tail (07 §9.3: visually distinguished).
    const at = (n: number) => timeX(a, (n - 1) * w.bucket);
    const cw = w.bucket * px;
    const firstIn = Math.floor(inPoint / w.bucket) + 1;
    const lastIn = Math.ceil(outPoint / w.bucket);
    const lastBucket = w.frames[w.frames.length - 1]?.frame ?? 0;
    drawWave(ctx, w.frames, 1, firstIn - 1, at, cw, top, h, C.waveTrimmed);
    drawWave(ctx, w.frames, firstIn, lastIn, at, cw, top, h, C.wave);
    drawWave(ctx, w.frames, lastIn + 1, lastBucket, at, cw, top, h, C.waveTrimmed);
  }
  ctx.fillStyle = C.envelope;
  ctx.fillRect(timeX(a, inPoint), SOURCE.ruler - 3, timeX(a, outPoint) - timeX(a, inPoint), 3);
  ctx.fillStyle = C.handle;
  ctx.fillRect(timeX(a, inPoint) - 1, top, 2, h);
  ctx.fillRect(timeX(a, outPoint) - 1, top, 2, h);
  // The envelope (full level at the top, 07 §9.5), with the dragged point where it would go.
  const g = m.ghost?.point;
  const points = g
    ? g.at
      ? p.envelope.map((e, i) => (i === g.index ? (g.at ?? e) : e))
      : p.envelope.filter((_, i) => i !== g.index)
    : p.envelope;
  ctx.strokeStyle = C.envelope;
  ctx.lineWidth = 1.5;
  envelopePath(ctx, a, points, inPoint, outPoint);
  ctx.fillStyle = C.envelope;
  for (const e of points) {
    ctx.beginPath();
    ctx.arc(timeX(a, e.time), levelY(a, e.left), 3.5, 0, 2 * Math.PI);
    ctx.fill();
  }
  // The playback pointer: a line through the panel and a mark on the ruler, where a click or drag sets it.
  if (m.pointer !== undefined && m.pointer !== null) {
    const x = timeX(a, m.pointer);
    ctx.fillStyle = C.current;
    ctx.fillRect(x - 0.5, 0, 1, a.height);
    ctx.beginPath();
    ctx.moveTo(x - 4, 0);
    ctx.lineTo(x + 4, 0);
    ctx.lineTo(x, 6);
    ctx.fill();
  }
}
