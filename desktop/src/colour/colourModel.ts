// The Colour panel's model (03 §2; M7 design note 3 §3): the answers of the four reads it shows, parsed; the chip's
// picture from a swatch's value; and which reads a colour event makes stale. The panel keeps no state an agent's command
// would not change: every value here is a copy of a kernel answer, read again when an event says it changed.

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

/** The chip's picture over its checker (design note 3 §3.3): the swatch's value in `styleId`. A solid fills it; a
 *  linear gradient runs left to right; a radial one in rings from the centre; a texture shows the kernel's thumbnail.
 *  `null` when the swatch has no value in the style (the chip shows the checker alone). */
export function chipBackground(s: Swatch, styleId: string): string | null {
  const v = s.values[styleId];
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
