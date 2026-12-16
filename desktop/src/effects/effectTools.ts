// The effect types the window offers (06 §2.5; M7 C7.2b, design note 5 §3).

export interface EffectTool {
  readonly type: string;
  readonly label: string;
  /** A type a later checkpoint brings. */
  readonly owner?: string;
}

/** In the catalogue's order (06 §2.1). A Skeleton is made with the Bone tools. */
export const EFFECT_TOOLS: readonly EffectTool[] = [
  { type: 'colourTransform', label: 'Colour Transform' },
  { type: 'clipping', label: 'Clipping' },
  { type: 'dropShadow', label: 'Drop Shadow' },
  { type: 'blur', label: 'Blur' },
  { type: 'shake', label: 'Shake' },
  { type: 'natureParticles', label: 'Particle Nature', owner: 'M7 C7.3' },
  { type: 'actionParticles', label: 'Particle Impact', owner: 'M7 C7.3' },
];

/** Whether `type` has an icon (`effectIcons.tsx`): the types that are built. */
export const hasEffectIcon = (type: string): boolean => EFFECT_TOOLS.some((t) => t.type === type && !t.owner);
