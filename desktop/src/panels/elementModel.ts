// The Properties panel's Element page: the element read model and the owners of the fields M5 does not build
// (04 §6.1, §6.3; ruling E-59).

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

/** The transform owner (05's semantics; E-59). */
export const TRANSFORM_OWNER = 'M6';
/** The velocity function editor's owner. */
export const VELOCITY_OWNER = 'M6 C6.2';
/** The sound panel's buttons (07 §5; M8 design note 5 section 7): each a command on the current sound element. */
export const SOUND_BUTTONS: readonly {
  readonly id: string;
  readonly label: string;
  readonly command: string;
  readonly params: (elementId: string) => Record<string, unknown>;
}[] = [
  { id: 'import', label: 'Import…', command: 'sound.import', params: (elementId) => ({ elementId }) },
  { id: 'edit', label: 'Edit Sound', command: 'sound.editor.open', params: (elementId) => ({ elementId }) },
  {
    id: 'lipSync',
    label: 'Lip-sync',
    command: 'lipsync.panel.open',
    params: (soundElementId) => ({ soundElementId }),
  },
];

export interface ElementFacts {
  readonly id: string;
  readonly name: string;
  readonly type: string;
  readonly start: number;
  readonly duration: number;
  readonly loops: number;
  readonly annotation: boolean;
  readonly role: string;
  readonly deformable: boolean;
}

export function parseElement(v: unknown): ElementFacts | null {
  const o = obj(v);
  const s = (k: string) => (typeof o[k] === 'string' ? o[k] : null);
  const n = (k: string) => (typeof o[k] === 'number' ? o[k] : null);
  const id = s('id');
  const name = s('name');
  const type = s('elementType') ?? s('type');
  if (id === null || name === null || type === null) return null;
  return {
    id,
    name,
    type,
    start: n('start') ?? 1,
    duration: n('duration') ?? 0,
    loops: n('loops') ?? 1,
    annotation: o['annotation'] === true || type === 'annotation',
    role: s('role') ?? 'normal',
    deformable: o['deformable'] === true,
  };
}
