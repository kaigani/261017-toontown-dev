// The camera page's model (05 §12.3; design note 10 §5): `anim.camera.get`'s result as the page shows it. Pure.

/** The camera as the page shows it (`anim.camera.get`). */
export interface CameraFacts {
  readonly position: { readonly x: number; readonly y: number; readonly z: number };
  readonly roll: number;
  readonly fovMode: 'static' | 'dynamic';
  readonly fov: number;
  readonly resolution: { readonly w: number; readonly h: number } | null;
}

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);

/** The page's facts from `anim.camera.get`'s result, or null when it lacks a member the page shows. */
export function parseCamera(result: unknown): CameraFacts | null {
  const r = obj(result);
  const p = obj(r['position']);
  const x = num(p['x']);
  const y = num(p['y']);
  const z = num(p['z']);
  const roll = num(r['roll']);
  const fov = num(r['fov']);
  const mode = r['fovMode'];
  if (x === null || y === null || z === null || roll === null || fov === null) return null;
  if (mode !== 'static' && mode !== 'dynamic') return null;
  const res = obj(r['resolution']);
  const w = num(res['w']);
  const h = num(res['h']);
  return {
    position: { x, y, z },
    roll,
    fovMode: mode,
    fov,
    resolution: w !== null && h !== null ? { w, h } : null,
  };
}
