// The waveforms the Timeline and the Exposure Sheet draw in a sound clip (07 §6.1, §7.1; M8 C8.1b, design note 1 §7):
// the kernel's summary of each placement's mix (`sound.waveform.get`, min and max of the samples after the placement's
// gain), per pixel column where a frame is wider than a pixel (07 lines 231-233: `bucketsPerFrame` from the zoom, up to
// the kernel's 32; C81B-R1S-03), read once a clip is shown and again when it changes: the zoom's buckets, its span or
// file (the rows' answer), or a `sound.element.changed` naming it (its in-point, envelope or volume), an undo or redo, a
// project opened. The bar is drawn solid while a read is out, when a read fails, and when Waveform Display is off
// (`sound.waveforms.set`, 07 §8).
import { useEffect, useMemo, useRef, useState } from 'react';

import type { EngineApi } from '../ipc';

/** One frame's summary: the lowest and highest sample (07 §15.4 `WaveformSummary`), -1..1 unless the placement's
 *  gain takes it past full scale (the kernel reads before the limiter, SI-286); drawings clamp it. */
export interface WaveFrame {
  readonly frame: number;
  /** The bucket within the frame (0-based) when the frame was read in several (`bucketsPerFrame` above 1). */
  readonly bucket?: number;
  readonly min: number;
  readonly max: number;
}

/** A shown placement: its id and what the rows say of it (a change of either reads its waveform again). */
export interface WaveClip {
  readonly clipId: string;
  readonly from: number;
  readonly to: number;
  readonly file: string;
  /** What else of the placement its waveform depends on, where no `sound.element.changed` follows a change of it (the
   *  sound element editor's working copy: its in- and out-point, loops, volume, envelope). */
  readonly rev?: string;
}

export type Waveforms = ReadonlyMap<string, readonly WaveFrame[]>;

const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const clamp = (v: number) => Math.max(-1, Math.min(1, v));

/** The frames of a `sound.waveform.get` answer, as read (a peak past full scale kept); null for a pending or
 *  malformed one. */
export function parseWaveform(v: unknown): WaveFrame[] | null {
  if (typeof v !== 'object' || v === null) return null;
  const frames = (v as Record<string, unknown>)['frames'];
  if (!Array.isArray(frames)) return null;
  const out: WaveFrame[] = [];
  for (const f of frames as unknown[]) {
    if (typeof f !== 'object' || f === null) return null;
    const r = f as Record<string, unknown>;
    if (!num(r['frame']) || !num(r['min']) || !num(r['max'])) return null;
    const bucket = r['bucket'];
    out.push(
      num(bucket)
        ? { frame: r['frame'], bucket, min: r['min'], max: r['max'] }
        : { frame: r['frame'], min: r['min'], max: r['max'] },
    );
  }
  return out;
}

/** Whether a waveform's peak passes full scale (07 §9.5: the editor's clip indicator). */
export const clips = (frames: readonly WaveFrame[]): boolean => frames.some((f) => f.max > 1 || f.min < -1);

/** What a clip's waveform is read again on (with its buckets a frame, `perFrame`). */
export const clipKey = (c: WaveClip, perFrame = 1): string =>
  `${c.clipId}|${c.from}|${c.to}|${c.file}|${c.rev ?? ''}|${perFrame}`;

/** The most records one `sound.waveform.get` answers (SI-286). */
export const MAX_RECORDS = 100_000;
/** The kernel's most buckets a frame. */
export const MAX_PER_FRAME = 32;

/** A clip's buckets a frame at `pxPerFrame` pixels a frame: one a pixel column (07 lines 231-233), at least one (a
 *  column of several frames draws each at its column, so their union), at most the kernel's 32, and few enough that the
 *  clip's frames fit one answer. */
export function bucketsPerFrame(pxPerFrame: number, frames: number): number {
  const fit = Math.floor(MAX_RECORDS / Math.max(1, frames));
  return Math.max(1, Math.min(MAX_PER_FRAME, Math.round(pxPerFrame), fit));
}

/** The events after which every shown waveform is read again. */
const ALL = new Set(['doc.undone', 'doc.redone', 'project.opened', 'project.closed']);

/** The waveforms of the clips shown, by clip id. With `switchable` (the Timeline and the Exposure Sheet, 07 §8) none is
 *  read while Waveform Display is off (the bars are solid): the switch (per user) is read once per engine with
 *  `sound.settings.get` and followed by the view notice's `soundWaveforms` (`shell.timelineView`, sent when it changes;
 *  `sound.waveforms.set` and `timeline.soundWaveforms.set` are one state); until the read answers it is taken as on, its
 *  default. The sound element editor's panels always show theirs (07 §9.2). */
export function useWaveforms(
  engine: EngineApi,
  clips: readonly WaveClip[],
  switchable = true,
  pxPerFrame = 1,
): Waveforms {
  const [switchOn, setEnabled] = useState(true);
  const enabled = !switchable || switchOn;
  // Every answer kept, by clip id with the key it was read for; what is returned is the shown clips' current ones.
  const [answers, setAnswers] = useState<ReadonlyMap<string, { key: string; frames: readonly WaveFrame[] }>>(
    () => new Map(),
  );
  // The key each clip was last asked for (one read a clip and key), and the clips an event made stale.
  const asked = useRef(new Map<string, string>());
  const [stale, setStale] = useState(0);
  const keys = clips.map((c) => clipKey(c, bucketsPerFrame(pxPerFrame, c.to - c.from + 1))).join('\n');

  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    let notices = 0;
    void engine
      .onEvent((e) => {
        if (e.name === 'sound.element.changed') {
          const ids = (e.payload as { placementIds?: unknown } | null)?.placementIds;
          if (Array.isArray(ids)) for (const id of ids) if (typeof id === 'string') asked.current.delete(id);
          setStale((n) => n + 1);
        } else if (ALL.has(e.name)) {
          asked.current.clear();
          setStale((n) => n + 1);
        } else if (e.name === 'shell.timelineView') {
          const on = (e.payload as { soundWaveforms?: unknown } | null)?.soundWaveforms;
          if (typeof on === 'boolean') {
            notices += 1;
            setEnabled(on);
          }
        }
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        if (!switchable) return;
        // The switch as it is now; an answer overtaken by a notice is dropped (the notice is newer).
        const before = notices;
        void engine
          .run('sound.settings.get', {})
          .done.then((env) => {
            if (stopped || notices !== before || env.status !== 'ok') return;
            const on = (env.result as { waveforms?: unknown } | null)?.waveforms;
            if (typeof on === 'boolean') setEnabled(on);
          })
          .catch(() => undefined);
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, switchable]);

  useEffect(() => {
    if (!enabled) {
      asked.current.clear();
      return;
    }
    for (const key of keys.split('\n')) {
      if (!key) continue;
      const id = key.slice(0, key.indexOf('|'));
      if (asked.current.get(id) === key) continue;
      asked.current.set(id, key);
      const per = Number(key.slice(key.lastIndexOf('|') + 1));
      void engine
        .run('sound.waveform.get', per > 1 ? { placementId: id, bucketsPerFrame: per } : { placementId: id })
        .done.then((env) => {
          // A newer read for this clip: the answer is dropped.
          if (asked.current.get(id) !== key) return;
          const frames = env.status === 'ok' ? parseWaveform(env.result) : null;
          setAnswers((m) => {
            const next = new Map(m);
            if (frames) next.set(id, { key, frames });
            else next.delete(id);
            return next;
          });
        })
        .catch(() => undefined);
    }
  }, [engine, keys, enabled, stale]);

  return useMemo(() => {
    const out = new Map<string, readonly WaveFrame[]>();
    if (!enabled) return out;
    for (const key of keys.split('\n')) {
      const id = key.slice(0, key.indexOf('|'));
      const a = answers.get(id);
      // An answer for an older span or file is not drawn: the bar is solid until the new one arrives.
      if (a?.key === key) out.set(id, a.frames);
    }
    return out;
  }, [answers, keys, enabled]);
}

/** Draws a clip's waveform over its bar: each frame in view a vertical span from its lowest to its highest sample,
 *  about the bar's middle, or each of its buckets in its own column when it was read in several (C81B-R1S-03). `x` is a
 *  frame's left edge, `cw` a frame's width; frames the waveform lacks are left solid. */
export function drawWave(
  ctx: {
    fillStyle: string | CanvasGradient | CanvasPattern;
    fillRect(x: number, y: number, w: number, h: number): void;
  },
  frames: readonly WaveFrame[],
  first: number,
  last: number,
  x: (frame: number) => number,
  cw: number,
  top: number,
  height: number,
  colour: string,
): void {
  const mid = top + height / 2;
  const half = height / 2;
  const per = frames.reduce((n, f) => Math.max(n, (f.bucket ?? 0) + 1), 1);
  const bw = cw / per;
  ctx.fillStyle = colour;
  for (const f of frames) {
    if (f.frame < first || f.frame > last) continue;
    const y0 = mid - clamp(f.max) * half;
    const y1 = mid - clamp(f.min) * half;
    // At least a line, so a silent frame shows as the middle line; a frame in one span keeps a gap before the next.
    const w = per > 1 ? Math.max(1, bw) : Math.max(1, cw - (cw > 3 ? 1 : 0));
    ctx.fillRect(x(f.frame) + (f.bucket ?? 0) * bw, y0, w, Math.max(1, y1 - y0));
  }
}

/** The summary of frame `f` in a clip's waveform (frames run in order, one a frame), or null if it lacks it. */
export function frameAt(frames: readonly WaveFrame[], f: number): WaveFrame | null {
  const first = frames[0];
  if (!first) return null;
  const hit = frames[f - first.frame];
  if (hit?.frame === f) return hit;
  return frames.find((w) => w.frame === f) ?? null;
}

/** Draws one frame of a waveform rotated so time runs down (the Exposure Sheet's cell, 07 §7.1): a horizontal span
 *  from the frame's lowest to its highest sample about the cell's middle, as tall as the row (less a gap between rows). */
export function drawWaveAcross(
  ctx: {
    fillStyle: string | CanvasGradient | CanvasPattern;
    fillRect(x: number, y: number, w: number, h: number): void;
  },
  w: WaveFrame,
  left: number,
  width: number,
  y: number,
  rh: number,
  colour: string,
): void {
  const mid = left + width / 2;
  const half = width / 2;
  const x0 = mid + clamp(w.min) * half;
  const x1 = mid + clamp(w.max) * half;
  ctx.fillStyle = colour;
  // At least a line, so a silent frame shows as the middle line.
  ctx.fillRect(x0, y, Math.max(1, x1 - x0), Math.max(1, rh - (rh > 3 ? 1 : 0)));
}

/** A sound asset's waveform on the editor's seconds axis (07 §9.3): its duration and one summary a bucket. */
export interface AssetFormat {
  readonly channels: number | null;
  readonly bitDepth: number | null;
  readonly sampleRate: number | null;
}

export interface AssetWave {
  readonly duration: number | null;
  /** The asset's format as `sound.asset.get` gives it (07 §2.4's properties line); null members are unknown. */
  readonly format: AssetFormat;
  /** Bucket seconds; bucket `frame` n covers (n - 1) * bucket .. n * bucket. */
  readonly bucket: number;
  readonly frames: readonly WaveFrame[];
}

/** The most buckets read for the current-sound panel: the kernel's most records an answer (the panel scrolls,
 *  C81B-R1S-02, so a source's later seconds are drawn too: at zoom 100 about 156 s of it). */
export const MAX_BUCKETS = MAX_RECORDS;

/** The bucket of a zoom: about two pixels (at least 1 ms, the kernel's least). */
export const bucketOf = (pxPerSecond: number): number => Math.max(0.001, 2 / Math.max(1e-6, pxPerSecond));

/** The current-sound panel's asset: its duration (`sound.asset.get`) and its waveform at the panel's zoom
 *  (`sound.waveform.get {assetId, bucketSeconds}`), read when the asset or the zoom changes and after a project opened;
 *  null while no asset is shown or its first read is out. */
export function useAssetWave(
  engine: EngineApi,
  assetId: string | null,
  pxPerSecond: number,
): AssetWave | null {
  const bucket = bucketOf(pxPerSecond);
  const key = assetId ? `${assetId}|${bucket}` : '';
  const [answer, setAnswer] = useState<{ key: string; wave: AssetWave } | null>(null);
  const [opened, setOpened] = useState(0);

  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        if (e.name === 'project.opened') setOpened((n) => n + 1);
      })
      .then((u) => {
        if (stopped) u();
        else off = u;
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);

  useEffect(() => {
    if (!assetId) return;
    const run = { live: true };
    const live = () => run.live;
    void (async () => {
      const info = await engine.run('sound.asset.get', { assetId }).done;
      if (!live()) return;
      const r = (info.status === 'ok' ? info.result : null) as Record<string, unknown> | null;
      const n = (k: string): number | null => {
        const v = r?.[k];
        return num(v) ? v : null;
      };
      const duration = n('durationSec');
      const format = { channels: n('channels'), bitDepth: n('bitDepth'), sampleRate: n('sampleRate') };
      const count =
        duration === null ? MAX_BUCKETS : Math.max(1, Math.min(MAX_BUCKETS, Math.ceil(duration / bucket)));
      const env = await engine.run('sound.waveform.get', {
        assetId,
        bucketSeconds: bucket,
        startFrame: 1,
        endFrame: count,
      }).done;
      if (!live()) return;
      const frames = env.status === 'ok' ? (parseWaveform(env.result) ?? []) : [];
      setAnswer({ key: `${assetId}|${bucket}`, wave: { duration, format, bucket, frames } });
    })().catch(() => undefined);
    return () => {
      run.live = false;
    };
  }, [engine, assetId, bucket, opened]);

  return answer?.key === key ? answer.wave : null;
}
