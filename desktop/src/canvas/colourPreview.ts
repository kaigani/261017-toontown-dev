// The colour editor's preview in a canvas (M7 design note 3 §4.2; ruling G-5, the reduced form). The editor's pending
// value arrives by the host relay (`colour-preview`, to every window); each canvas draws it in place of the committed
// value until a `null` relay clears it. Nothing here is the kernel's: reads, renders, export and save answer the
// committed value (condition 1).
//
// A preview names its colour and the style it was made in. It applies where that style is the one the current scene
// uses for the colour's palette (style ids are unique in a project, so a preview applies when the scene's style map
// holds its style): the map is read when the first preview arrives and again when the scene or its styles change, one
// read at a time, the newest answer applied. A solid replaces the colour's entry in the scene answer's `colours`; a
// gradient's stops replace the stops of the colour's gradient records (the renderer's `setGradientStops`).
import type { ColourPreview, EngineApi, EngineEvent } from '../ipc';
import { readGate } from '../state/readGate';
import type { Rgba } from './format';

/** A decoded preview value: a solid's colour or a gradient's stops (position, RGBA); a texture is not previewed. */
export type PreviewValue =
  { readonly solid: Rgba } | { readonly stops: readonly (readonly [number, Rgba])[] };

function hexRgba(v: unknown): Rgba | null {
  if (typeof v !== 'string') return null;
  const m = /^#([0-9a-fA-F]{8})$/.exec(v);
  if (!m?.[1]) return null;
  const n = parseInt(m[1], 16);
  return [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
}

/** The relay's value as the canvas draws it, or `null` (a clear, a texture, or a malformed value: the committed value
 *  is drawn). */
export function decodePreview(value: Record<string, unknown> | null): PreviewValue | null {
  if (value === null) return null;
  if ('rgba' in value) {
    const c = hexRgba(value['rgba']);
    return c ? { solid: c } : null;
  }
  const stops = value['stops'];
  if (!Array.isArray(stops) || stops.length < 2) return null;
  const out: [number, Rgba][] = [];
  for (const s of stops as unknown[]) {
    if (typeof s !== 'object' || s === null) return null;
    const o = s as Record<string, unknown>;
    const p = o['position'];
    const c = hexRgba(o['rgba']);
    if (typeof p !== 'number' || !Number.isFinite(p) || p < 0 || p > 1 || !c) return null;
    out.push([p, c]);
  }
  return { stops: out.sort((a, b) => a[0] - b[0]) };
}

/** The previews of one window, from the relay, with the current scene's style map. */
export interface PreviewSource {
  /** Bumped at every change that can change what a canvas draws. */
  readonly version: number;
  /** The previews that apply now: colour id → value. */
  applying(): ReadonlyMap<string, PreviewValue>;
  /** The previews made in this style, whatever the scene shows: colour id → value (the Colour panel's chips). */
  inStyle(styleId: string): ReadonlyMap<string, PreviewValue>;
  /** Fed by the relay (exposed for tests). */
  relay(p: ColourPreview): void;
  /** Fed by the engine events (exposed for tests). */
  event(e: EngineEvent): void;
  /** Calls `fn` at every change; answers its removal. */
  subscribe(fn: () => void): () => void;
}

/** A source over `engine` (one per window: `previewSourceOf`). `readStyles` answers the current scene's style map
 *  (palette id → style id), or `null` when unknown. */
export function createPreviewSource(readStyles: () => Promise<Record<string, string> | null>): PreviewSource {
  const previews = new Map<string, { styleId: string; value: PreviewValue }>();
  let styles: ReadonlySet<string> | null = null;
  let stale = true;
  const gate = readGate();
  const listeners = new Set<() => void>();
  const src = {
    version: 0,
    applying(): ReadonlyMap<string, PreviewValue> {
      const out = new Map<string, PreviewValue>();
      if (!styles) return out;
      for (const [colourId, p] of previews) if (styles.has(p.styleId)) out.set(colourId, p.value);
      return out;
    },
    inStyle(styleId: string): ReadonlyMap<string, PreviewValue> {
      const out = new Map<string, PreviewValue>();
      for (const [colourId, p] of previews) if (p.styleId === styleId) out.set(colourId, p.value);
      return out;
    },
    relay(p: ColourPreview) {
      const value = decodePreview(p.value);
      if (value === null) {
        if (!previews.delete(p.colourId)) return;
      } else previews.set(p.colourId, { styleId: p.styleId, value });
      changed();
      if (value !== null && stale) refresh();
    },
    event(e: EngineEvent) {
      const p =
        typeof e.payload === 'object' && e.payload !== null ? (e.payload as Record<string, unknown>) : {};
      const scene =
        e.name === 'colour.sceneStyle.changed' ||
        e.name === 'colour.style.changed' ||
        e.name === 'project.opened' ||
        e.name === 'project.closed' ||
        (e.name === 'app.state.changed' &&
          Array.isArray(p['changed']) &&
          (p['changed'] as unknown[]).includes('scene'));
      if (!scene) return;
      stale = true;
      // A pending value is of the project it was chosen in; the next one may have the same colour ids (G-47 item 1).
      if (previews.size > 0 && (e.name === 'project.opened' || e.name === 'project.closed')) {
        previews.clear();
        changed();
      }
      if (previews.size > 0) refresh();
    },
    subscribe(fn: () => void) {
      listeners.add(fn);
      return () => {
        listeners.delete(fn);
      };
    },
  };
  function changed() {
    src.version += 1;
    for (const fn of listeners) fn();
  }
  function refresh() {
    stale = false;
    const live = gate();
    void readStyles().then(
      (map) => {
        if (!live()) return;
        styles = map ? new Set(Object.values(map)) : null;
        changed();
      },
      () => {
        if (live()) stale = true;
      },
    );
  }
  return src;
}

const sources = new WeakMap<EngineApi, PreviewSource>();

/** The window's preview source over its engine: one relay subscription and one event subscription per window. */
export function previewSourceOf(engine: EngineApi): PreviewSource {
  const known = sources.get(engine);
  if (known) return known;
  const src = createPreviewSource(async () => {
    const env = await engine.run('colour.sceneStyles.get', {}).done;
    if (env.status !== 'ok' || typeof env.result !== 'object' || env.result === null) return null;
    const map = (env.result as Record<string, unknown>)['styles'];
    if (typeof map !== 'object' || map === null) return null;
    const out: Record<string, string> = {};
    for (const [k, v] of Object.entries(map)) if (typeof v === 'string') out[k] = v;
    return out;
  });
  sources.set(engine, src);
  void engine.onColourPreview?.((p) => {
    src.relay(p);
  });
  void engine.onEvent((e) => {
    src.event(e);
  });
  return src;
}

/** The scene answer's solid colours with the applying solid previews in place: the same object when none applies. */
export function withSolidPreviews(
  colours: Record<string, Rgba>,
  applying: ReadonlyMap<string, PreviewValue>,
): Record<string, Rgba> {
  let out: Record<string, Rgba> | null = null;
  for (const [colourId, v] of applying) {
    if (!('solid' in v) || !(colourId in colours)) continue;
    out ??= { ...colours };
    out[colourId] = [...v.solid];
  }
  return out ?? colours;
}

/** The applying gradient previews: colour id → stops. */
export function gradientPreviews(
  applying: ReadonlyMap<string, PreviewValue>,
): ReadonlyMap<string, readonly (readonly [number, Rgba])[]> {
  const out = new Map<string, readonly (readonly [number, Rgba])[]>();
  for (const [colourId, v] of applying) if ('stops' in v) out.set(colourId, v.stops);
  return out;
}
