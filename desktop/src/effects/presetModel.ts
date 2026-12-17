// The preset grid's facts (06 §3.7; M7 C7.2b, design note 5 §5.3), pure: `fx.preset.list`'s answer, the order of the
// buttons, and the two menus.
import type { MenuGroup } from '../shell/contextMenuModel';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null ? (v as Obj) : {});

export interface PresetRef {
  readonly id: string;
  readonly name: string;
  readonly source: 'builtin' | 'user';
  readonly effectType: string;
  /** Of a particle effect's preset: the type it gives its block. */
  readonly particleType: string | null;
}

export function parsePresets(v: unknown): PresetRef[] {
  const list = obj(v)['presets'];
  if (!Array.isArray(list)) return [];
  return list.flatMap((raw: unknown) => {
    const o = obj(raw);
    const { id, name, effectType } = o;
    if (typeof id !== 'string' || typeof name !== 'string' || typeof effectType !== 'string') return [];
    const particleType = typeof o['particleType'] === 'string' ? o['particleType'] : null;
    return [{ id, name, effectType, particleType, source: o['source'] === 'user' ? 'user' : 'builtin' }];
  });
}

/** A type's presets as the grid shows them: the built-in ones first, each kind in the kernel's order. */
export const presetsOf = (all: readonly PresetRef[], type: string): PresetRef[] => {
  const own = all.filter((p) => p.effectType === type);
  return [...own.filter((p) => p.source === 'builtin'), ...own.filter((p) => p.source === 'user')];
};

/** What a preset is given to, or saved from: an effect, of a particle effect one block. */
export interface PresetTarget extends Record<string, string> {
  readonly effectId: string;
}

/** A preset button's menu. Rename and Delete of a built-in one are the kernel's refusal, with its reason. */
export function presetMenu(preset: PresetRef, target: PresetTarget): MenuGroup[] {
  const p = { presetId: preset.id };
  return [
    {
      label: preset.name,
      items: [
        { id: 'apply', label: 'Apply', command: 'fx.preset.apply', params: { ...p, ...target } },
        { id: 'rename', label: 'Rename…', command: 'fx.preset.rename', params: p },
        { id: 'export', label: 'Export…', command: 'fx.preset.export', params: { presetIds: [preset.id] } },
        { id: 'delete', label: 'Delete…', command: 'fx.preset.delete', params: p },
      ],
    },
  ];
}

export const NO_OWN_PRESET = 'you have saved no preset yet';

/** The grid's own menu. */
export function presetsMenu(all: readonly PresetRef[], target: PresetTarget): MenuGroup[] {
  const own = all.filter((p) => p.source === 'user').map((p) => p.id);
  return [
    {
      label: 'Presets',
      items: [
        { id: 'save', label: 'Save as Preset…', command: 'fx.preset.create', params: { ...target } },
        { id: 'import', label: 'Import…', command: 'fx.preset.import', params: {} },
        {
          id: 'exportAll',
          label: 'Export All of Mine…',
          command: 'fx.preset.export',
          params: { presetIds: own },
          ...(own.length === 0 ? { unavailable: NO_OWN_PRESET } : {}),
        },
      ],
    },
  ];
}
