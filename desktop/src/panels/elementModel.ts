// The Properties panel's Element page: the element read model and the owners of the fields M5 does not build
// (04 §6.1, §6.3; ruling E-59).

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

/** The transform owner (05's semantics; E-59). */
export const TRANSFORM_OWNER = 'M6';
/** The velocity function editor's owner. */
export const VELOCITY_OWNER = 'M6 C6.2';
/** The sound panel's owner (07). */
export const SOUND_OWNER = 'M8';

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
