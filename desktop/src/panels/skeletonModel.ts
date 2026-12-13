// The Properties panel's bone and skeleton pages (05 §13.5, §13.6; M6 C6.3b, design note 13 §5): the read model of
// `anim.skeleton.get`, the one read both pages share.

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);

export interface BoneValues {
  x: number;
  y: number;
  rotation: number;
  length: number;
}

export interface BoneFacts {
  id: string;
  name: string;
  parentBoneId: string | null;
  /** The setup values (`anim.bone.rest.set`). */
  rest: BoneValues;
  /** The values at the read's frame (`anim.bone.pose.set` keys them). */
  current: BoneValues;
  influence: {
    type: 'infinite' | 'elliptical';
    lengthRadius: number;
    widthRadius: number;
    /** A custom region's vertex count; 0 without one. */
    regionVertices: number;
  };
}

export type VectorQuality = 'low' | 'medium' | 'high' | 'highest';
export const VECTOR_QUALITIES: readonly (readonly [VectorQuality, string])[] = [
  ['low', 'Low'],
  ['medium', 'Medium'],
  ['high', 'High'],
  ['highest', 'Highest'],
];

export interface SkeletonFacts {
  skeletonId: string;
  /** `#RRGGBBAA`, or null for the preference's colour. */
  boneColour: string | null;
  showTrack: boolean;
  showRoot: boolean;
  showBones: boolean;
  showInfluence: boolean;
  vectorQuality: VectorQuality;
  deformationEnabled: boolean;
  bones: BoneFacts[];
}

function values(v: unknown): BoneValues {
  const o = obj(v);
  return { x: num(o['x']), y: num(o['y']), rotation: num(o['rotation']), length: num(o['length'], 1) };
}

export function parseSkeleton(v: unknown): SkeletonFacts | null {
  const o = obj(v);
  if (typeof o['skeletonId'] !== 'string' || !Array.isArray(o['bones'])) return null;
  const q = o['vectorQuality'];
  const bones = (o['bones'] as unknown[]).flatMap((b): BoneFacts[] => {
    const r = obj(b);
    if (typeof r['id'] !== 'string') return [];
    const inf = obj(r['influence']);
    return [
      {
        id: r['id'],
        name: typeof r['name'] === 'string' ? r['name'] : '',
        parentBoneId: typeof r['parentBoneId'] === 'string' ? r['parentBoneId'] : null,
        rest: values(r['rest']),
        current: values(r['current']),
        influence: {
          type: inf['type'] === 'elliptical' ? 'elliptical' : 'infinite',
          lengthRadius: num(inf['lengthRadius']),
          widthRadius: num(inf['widthRadius']),
          regionVertices: Array.isArray(inf['region']) ? inf['region'].length : 0,
        },
      },
    ];
  });
  return {
    skeletonId: o['skeletonId'],
    boneColour: typeof o['boneColour'] === 'string' ? o['boneColour'] : null,
    showTrack: o['showTrack'] === true,
    showRoot: o['showRoot'] !== false,
    showBones: o['showBones'] !== false,
    showInfluence: o['showInfluence'] === true,
    vectorQuality: VECTOR_QUALITIES.some(([k]) => k === q) ? (q as VectorQuality) : 'medium',
    deformationEnabled: o['deformationEnabled'] !== false,
    bones,
  };
}
