// The Colour panel's model (03 §2; M7 design note 3 §3): the answers of the four reads it shows, parsed; the chip's
// picture from a swatch's value; and which reads a colour event makes stale. The panel keeps no state an agent's command
// would not change: every value here is a copy of a kernel answer, read again when an event says it changed.

import type { PreviewValue } from '../canvas/colourPreview';

export type SwatchKind = 'solid' | 'linearGradient' | 'radialGradient' | 'texture';

export interface Stop {
  readonly position: number;
  readonly rgba: string;
}

export type SwatchValue =
  | { readonly rgba: string }
  | { readonly stops: readonly Stop[] }
  | { readonly image: string; readonly tile?: boolean; readonly width?: number; readonly height?: number };

export interface Swatch {
  readonly colourId: string;
  readonly name: string;
  readonly kind: SwatchKind;
  readonly deformable: boolean;
  readonly values: Readonly<Record<string, SwatchValue>>;
  /** The kernel's picture of the current scene's value (`colour.palette.get {thumbnails}`), a base64 PNG. */
  readonly thumbnail?: string;
}

export interface StyleRef {
  readonly id: string;
  readonly name: string;
}

export interface PaletteRef {
  readonly id: string;
  readonly name: string;
  readonly hidden: boolean;
  readonly styles: readonly StyleRef[];
  readonly swatchCount: number;
}

export interface PaletteList {
  readonly palettes: readonly PaletteRef[];
  readonly currentPaletteId: string | null;
}

export interface Palette {
  readonly id: string;
  readonly name: string;
  readonly hidden: boolean;
  readonly styles: readonly StyleRef[];
  readonly swatches: readonly Swatch[];
}

export interface CurrentColour {
  readonly paletteId: string;
  readonly colourId: string | null;
  /** The current scene's style of the current palette. */
  readonly styleId: string;
}

type Json = Record<string, unknown>;

const isObj = (v: unknown): v is Json => typeof v === 'object' && v !== null && !Array.isArray(v);
const str = (v: unknown): v is string => typeof v === 'string';
const KINDS: ReadonlySet<string> = new Set(['solid', 'linearGradient', 'radialGradient', 'texture']);

function styles(v: unknown): StyleRef[] | null {
  if (!Array.isArray(v)) return null;
  const out: StyleRef[] = [];
  for (const s of v) {
    if (!isObj(s) || !str(s['id']) || !str(s['name'])) return null;
    out.push({ id: s['id'], name: s['name'] });
  }
  return out;
}

function value(v: unknown): SwatchValue | null {
  if (!isObj(v)) return null;
  if (str(v['rgba'])) return { rgba: v['rgba'] };
  if (Array.isArray(v['stops'])) {
    const stops: Stop[] = [];
    for (const s of v['stops']) {
      if (!isObj(s) || typeof s['position'] !== 'number' || !str(s['rgba'])) return null;
      stops.push({ position: s['position'], rgba: s['rgba'] });
    }
    return { stops };
  }
  if (str(v['image'])) {
    return {
      image: v['image'],
      ...(typeof v['tile'] === 'boolean' ? { tile: v['tile'] } : {}),
      ...(typeof v['width'] === 'number' ? { width: v['width'] } : {}),
      ...(typeof v['height'] === 'number' ? { height: v['height'] } : {}),
    };
  }
  return null;
}

function swatch(v: unknown): Swatch | null {
  if (!isObj(v) || !str(v['colourId']) || !str(v['name']) || !str(v['kind']) || !KINDS.has(v['kind']))
    return null;
  if (!isObj(v['values'])) return null;
  const values: Record<string, SwatchValue> = {};
  for (const [k, raw] of Object.entries(v['values'])) {
    const parsed = value(raw);
    if (!parsed) return null;
    values[k] = parsed;
  }
  return {
    colourId: v['colourId'],
    name: v['name'],
    kind: v['kind'] as SwatchKind,
    deformable: v['deformable'] === true,
    values,
    ...(str(v['thumbnail']) ? { thumbnail: v['thumbnail'] } : {}),
  };
}

/** `colour.palette.list`'s answer, or null when it is malformed. */
export function parsePaletteList(v: unknown): PaletteList | null {
  if (!isObj(v) || !Array.isArray(v['palettes'])) return null;
  const palettes: PaletteRef[] = [];
  for (const p of v['palettes']) {
    const st = isObj(p) ? styles(p['styles']) : null;
    if (!isObj(p) || !st || !str(p['id']) || !str(p['name']) || typeof p['swatchCount'] !== 'number')
      return null;
    palettes.push({
      id: p['id'],
      name: p['name'],
      hidden: p['hidden'] === true,
      styles: st,
      swatchCount: p['swatchCount'],
    });
  }
  const current = v['currentPaletteId'];
  return { palettes, currentPaletteId: str(current) ? current : null };
}

/** `<prefix> N` with the smallest N no name has: the kernel's own rule for a default name (03 §1.9, §3.1). */
export function freeName(prefix: string, taken: readonly string[]): string {
  const used = new Set(taken);
  let n = 1;
  while (used.has(`${prefix} ${String(n)}`)) n += 1;
  return `${prefix} ${String(n)}`;
}

/** `colour.palette.get`'s answer, or null when it is malformed. */
export function parsePalette(v: unknown): Palette | null {
  const st = isObj(v) ? styles(v['styles']) : null;
  if (!isObj(v) || !st || !str(v['id']) || !str(v['name']) || !Array.isArray(v['swatches'])) return null;
  const swatches: Swatch[] = [];
  for (const s of v['swatches']) {
    const parsed = swatch(s);
    if (!parsed) return null;
    swatches.push(parsed);
  }
  return { id: v['id'], name: v['name'], hidden: v['hidden'] === true, styles: st, swatches };
}

/** A style as `colour.style.list` answers it: with the scenes whose map selects it. */
export interface ListedStyle extends StyleRef {
  readonly sceneIds: readonly string[];
}

/** The palette the panel shows (design note 3 §3.6): its swatches with the values of `styleId`, the style the kernel
 *  resolved for the current scene (`colour.swatch.list`), and its styles (`colour.style.list`). */
export interface ShownPalette extends Palette {
  readonly styleId: string;
  readonly styles: readonly ListedStyle[];
}

/** `colour.swatch.list`'s answer: the palette, the style its values are of, and the swatches (each with the one
 *  value, none when the swatch has no value in that style), or null when it is malformed. */
export function parseSwatchList(
  v: unknown,
): { readonly paletteId: string; readonly styleId: string; readonly swatches: readonly Swatch[] } | null {
  if (!isObj(v) || !str(v['paletteId']) || !str(v['styleId']) || !Array.isArray(v['swatches'])) return null;
  const styleId = v['styleId'];
  const swatches: Swatch[] = [];
  for (const s of v['swatches']) {
    if (!isObj(s)) return null;
    const raw = s['value'];
    const parsed = swatch({ ...s, values: raw === null || raw === undefined ? {} : { [styleId]: raw } });
    if (!parsed) return null;
    swatches.push(parsed);
  }
  return { paletteId: v['paletteId'], styleId, swatches };
}

/** A swatch an event says changed in place: edited, or also moved, with the document revision the move was made at. */
export interface StaleSwatch {
  readonly moved: boolean;
  readonly rev: number | null;
}

/** The most single swatches read one by one; past it the palette is read whole. */
export const MAX_SWATCH_READS = 8;

/** The one swatch a colour event changed in the shown palette without adding or removing any (ruling G-21 item 4: one
 *  swatch's change reads that swatch, not its whole palette), or null when the event says more or another palette's. */
export function staleSwatch(
  name: string,
  payload: unknown,
  shown: string | null,
  rev: number | null,
): { readonly colourId: string; readonly stale: StaleSwatch } | null {
  if (name !== 'colour.swatch.changed' || !isObj(payload) || shown === null) return null;
  const change = payload['change'];
  if (payload['paletteId'] !== shown || !str(payload['colourId'])) return null;
  if (change !== 'edited' && change !== 'moved') return null;
  return { colourId: payload['colourId'], stale: { moved: change === 'moved', rev } };
}

/** One `colour.swatch.get` answer: the swatch with every style's value, its place, and the revision answered at. */
export interface ReadSwatch {
  readonly paletteId: string;
  readonly index: number;
  readonly swatch: Swatch;
  readonly rev: number | null;
}

export function parseSwatchGet(v: unknown, rev: unknown): ReadSwatch | null {
  if (!isObj(v) || !str(v['paletteId']) || typeof v['index'] !== 'number' || !isObj(v['swatch'])) return null;
  const parsed = swatch({ ...v['swatch'], ...(str(v['thumbnail']) ? { thumbnail: v['thumbnail'] } : {}) });
  const at = typeof rev === 'bigint' ? Number(rev) : rev;
  return (
    parsed && {
      paletteId: v['paletteId'],
      index: v['index'],
      swatch: parsed,
      rev: typeof at === 'number' ? at : null,
    }
  );
}

/**
 * The shown palette with the swatches read one by one put in, or null when the palette must be read whole: a swatch it
 * does not hold, a texture without its picture, more than one swatch moved, or a moved one whose answer is of another
 * revision than its move (its index then counts changes the list has not seen).
 */
export function withSwatches(
  p: ShownPalette,
  reads: readonly { readonly stale: StaleSwatch; readonly read: ReadSwatch }[],
): ShownPalette | null {
  if (reads.filter((r) => r.stale.moved).length > 1) return null;
  const swatches = [...p.swatches];
  for (const { stale, read } of reads) {
    const at = swatches.findIndex((s) => s.colourId === read.swatch.colourId);
    if (at < 0 || read.paletteId !== p.id) return null;
    if (read.swatch.kind === 'texture' && read.swatch.thumbnail === undefined) return null;
    const v = read.swatch.values[p.styleId];
    const next: Swatch = { ...read.swatch, values: v ? { [p.styleId]: v } : {} };
    if (!stale.moved) {
      swatches[at] = next;
      continue;
    }
    if (stale.rev === null || stale.rev !== read.rev || read.index >= swatches.length) return null;
    swatches.splice(at, 1);
    swatches.splice(read.index, 0, next);
  }
  return { ...p, swatches };
}

/** `colour.style.list`'s answer, or null when it is malformed. */
export function parseStyleList(v: unknown): ListedStyle[] | null {
  if (!isObj(v) || !Array.isArray(v['styles'])) return null;
  const out: ListedStyle[] = [];
  for (const s of v['styles']) {
    if (!isObj(s) || !str(s['id']) || !str(s['name']) || !Array.isArray(s['sceneIds'])) return null;
    out.push({ id: s['id'], name: s['name'], sceneIds: s['sceneIds'].filter(str) });
  }
  return out;
}

/** A style option's tooltip: how many scenes use it. */
export function styleUseText(s: ListedStyle): string {
  const n = s.sceneIds.length;
  return n === 0 ? 'Not used by a scene' : `Used by ${String(n)} scene${n === 1 ? '' : 's'}`;
}

/** `colour.usage.list {colourId}`'s answer as the usage line (design note 3 §3.6), or null when it is malformed. */
export function usageText(name: string, v: unknown): string | null {
  if (!isObj(v) || typeof v['total'] !== 'number' || !Array.isArray(v['uses'])) return null;
  const drawings = new Set<string>();
  for (const u of v['uses']) if (isObj(u) && str(u['drawingId'])) drawings.add(u['drawingId']);
  const total = v['total'];
  if (total === 0) return `${name}: not used`;
  const d = drawings.size;
  return `${name}: ${String(total)} use${total === 1 ? '' : 's'} in ${String(d)} drawing${d === 1 ? '' : 's'}`;
}

/** `colour.current.get`'s answer, or null when it is malformed or names no palette. */
export function parseCurrent(v: unknown): CurrentColour | null {
  if (!isObj(v) || !str(v['paletteId']) || !str(v['styleId'])) return null;
  const c = v['colourId'];
  return { paletteId: v['paletteId'], colourId: str(c) ? c : null, styleId: v['styleId'] };
}

/** `colour.sceneStyles.get`'s answer: palette id → the current scene's style id. */
export function parseSceneStyles(v: unknown): Readonly<Record<string, string>> | null {
  if (!isObj(v) || !isObj(v['styles'])) return null;
  const out: Record<string, string> = {};
  for (const [k, s] of Object.entries(v['styles'])) if (str(s)) out[k] = s;
  return out;
}

/** `#RRGGBBAA` → a CSS colour; anything else is transparent. */
export function cssColour(rgba: string): string {
  const m = /^#([0-9A-Fa-f]{6})([0-9A-Fa-f]{2})?$/.exec(rgba);
  if (!m) return 'transparent';
  const n = parseInt(m[1] ?? '000000', 16);
  const a = parseInt(m[2] ?? 'FF', 16) / 255;
  return `rgba(${String((n >> 16) & 255)}, ${String((n >> 8) & 255)}, ${String(n & 255)}, ${a.toFixed(3)})`;
}

function stopList(stops: readonly Stop[]): string {
  const sorted = [...stops].sort((a, b) => a.position - b.position);
  return sorted
    .map((s) => `${cssColour(s.rgba)} ${(Math.min(1, Math.max(0, s.position)) * 100).toFixed(2)}%`)
    .join(', ');
}

/** A pending value of the colour editor as a swatch value, when it suits the swatch's kind (a kind switched elsewhere
 *  leaves one that does not for an instant), else undefined. */
function pendingValue(kind: SwatchKind, p: PreviewValue): SwatchValue | undefined {
  const hex = (c: readonly number[]) =>
    `#${c.map((n) => n.toString(16).toUpperCase().padStart(2, '0')).join('')}`;
  if ('solid' in p) return kind === 'solid' ? { rgba: hex(p.solid) } : undefined;
  return kind === 'linearGradient' || kind === 'radialGradient'
    ? { stops: p.stops.map(([position, c]) => ({ position, rgba: hex(c) })) }
    : undefined;
}

/** The chip's picture over its checker (design note 3 §3.3): the swatch's value in `styleId`. A solid fills it; a
 *  linear gradient runs left to right; a radial one in rings from the centre; a texture shows the kernel's thumbnail.
 *  `null` when the swatch has no value in the style (the chip shows the checker alone). */
export function chipBackground(s: Swatch, styleId: string, pending?: PreviewValue): string | null {
  const v = (pending && pendingValue(s.kind, pending)) ?? s.values[styleId];
  if (!v) return null;
  if ('rgba' in v) return `linear-gradient(${cssColour(v.rgba)}, ${cssColour(v.rgba)})`;
  if ('stops' in v) {
    if (v.stops.length === 0) return null;
    return s.kind === 'radialGradient'
      ? `radial-gradient(circle closest-side, ${stopList(v.stops)})`
      : `linear-gradient(to right, ${stopList(v.stops)})`;
  }
  return s.thumbnail ? `url("data:image/png;base64,${s.thumbnail}") center / 100% 100% no-repeat` : null;
}

/** The reads one panel holds. */
export type ColourRead = 'palettes' | 'palette' | 'current' | 'sceneStyles';

/** Which of the panel's reads an engine event makes stale (design note 3 §3.2: only what changed). `palette` is the
 *  current palette's read; `shown` is that palette's id. */
export function readsFor(name: string, payload: unknown, shown: string | null): ColourRead[] {
  const p = isObj(payload) ? payload : {};
  const names = (id: unknown) => str(id) && id === shown;
  switch (name) {
    case 'colour.palette.changed':
      return names(p['paletteId']) ? ['palettes', 'palette', 'current'] : ['palettes', 'current'];
    case 'colour.swatch.changed':
      // A created or deleted swatch changes the list's count too.
      if (!names(p['paletteId'])) return p['change'] === 'edited' ? [] : ['palettes'];
      // In the hook an edit or a move reads that swatch alone (`staleSwatch`).
      return p['change'] === 'edited' || p['change'] === 'moved'
        ? ['palette']
        : ['palettes', 'palette', 'current'];
    case 'colour.style.changed':
      return names(p['paletteId'])
        ? ['palettes', 'palette', 'sceneStyles', 'current']
        : ['palettes', 'sceneStyles'];
    case 'colour.sceneStyle.changed':
      return names(p['paletteId']) ? ['sceneStyles', 'current', 'palette'] : ['sceneStyles'];
    case 'colour.current.changed':
      // The event names the palette and colour; the current palette's read follows when it is another palette.
      return names(p['paletteId']) ? ['current'] : ['current', 'palette', 'palettes'];
    // An opened or closed project changes everything (a reopened project sends no colour event).
    case 'project.opened':
    case 'project.closed':
      return ['palettes', 'palette', 'current', 'sceneStyles'];
    // A change of the current scene changes its styles, so the chips' values.
    case 'app.state.changed': {
      const changed = isObj(payload) && Array.isArray(payload['changed']) ? payload['changed'] : [];
      return changed.includes('scene') ? ['sceneStyles', 'current', 'palette'] : [];
    }
    default:
      return [];
  }
}
