// The renderer's options that are no preference key (06 §6.9; M7 C7.2b, design note 5 §5.4), staged by the Preferences
// window beside the keys and sent at OK as one `fx.renderer.options.set`. Pure.
import type { NumericRange } from '../shell/numeric';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null ? (v as Obj) : {});

export type RendererDraft = Readonly<Record<string, boolean | number>>;

export type OptionRow = { readonly name: string; readonly label: string; readonly note: string } & (
  { readonly kind: 'check' } | { readonly kind: 'megabytes'; readonly range: NumericRange }
);

/** The kernel's ranges (SI-265); it checks them again. */
export const OPTION_ROWS: readonly OptionRow[] = [
  {
    kind: 'check',
    name: 'overlayBuffering',
    label: 'Overlay buffering',
    note: 'Keeps the picture under a tool’s lines while they change. Turn it off if the drawing tools respond slowly.',
  },
  {
    kind: 'check',
    name: 'finalHighQualityTextures',
    label: 'High quality textures',
    note: 'Smooth images and textures in final renders.',
  },
  {
    kind: 'megabytes',
    name: 'finalTextureCacheMB',
    label: 'Texture cache size (MB)',
    note: 'Use a lower value if other applications slow down while you render. Kept now, used from M10.',
    range: { min: 64, max: 65_536, integer: true },
  },
  {
    kind: 'megabytes',
    name: 'previewCacheMB',
    label: 'Effect preview cache (MB)',
    note: 'How much the Effect preview panel keeps of what it has rendered.',
    range: { min: 50, max: 4_000, integer: true },
  },
];

/** The four options in `fx.renderer.options.get`'s answer, or null when one is missing. */
export function parseRendererOptions(v: unknown): RendererDraft | null {
  const values = obj(obj(v)['values']);
  const out: Record<string, boolean | number> = {};
  for (const r of OPTION_ROWS) {
    const x = values[r.name];
    const n = typeof x === 'bigint' ? Number(x) : x;
    if (r.kind === 'check' ? typeof n !== 'boolean' : typeof n !== 'number') return null;
    out[r.name] = n as boolean | number;
  }
  return out;
}

/** The recommended texture cache, MB (`fx.renderer.capabilities.get`). */
export function recommendedCache(v: unknown): number | null {
  const n = Number(obj(v)['recommendedTextureCacheMB']);
  return Number.isFinite(n) && n > 0 ? n : null;
}

/** Restore defaults, staged (06 §6.9's table). */
export const rendererDefaults = (recommended: number | null): RendererDraft => ({
  overlayBuffering: true,
  finalHighQualityTextures: true,
  previewCacheMB: 200,
  ...(recommended !== null ? { finalTextureCacheMB: recommended } : {}),
});

/** What OK sends: the staged values that differ from the kernel's, or null for nothing. */
export function rendererChanges(base: RendererDraft | null, staged: RendererDraft): RendererDraft | null {
  const out = Object.entries(staged).filter(([k, v]) => base !== null && base[k] !== v);
  return out.length > 0 ? Object.fromEntries(out) : null;
}
