// The effect types the window offers (06 §2.5; M7 C7.2b, design note 5 §3; the particle types M7 C7.3b, design note 7 §6.7).

export interface EffectTool {
  readonly type: string;
  readonly label: string;
}

/** In the catalogue's order (06 §2.1). A Skeleton is made with the Bone tools. */
export const EFFECT_TOOLS: readonly EffectTool[] = [
  { type: 'colourTransform', label: 'Colour Transform' },
  { type: 'clipping', label: 'Clipping' },
  { type: 'dropShadow', label: 'Drop Shadow' },
  { type: 'blur', label: 'Blur' },
  { type: 'shake', label: 'Shake' },
  { type: 'natureParticles', label: 'Particle Nature' },
  { type: 'actionParticles', label: 'Particle Impact' },
];

/** The two names of a particle effect: the `fx` commands' and its element's. Every other effect has one. */
const ELEMENT_TYPES: Readonly<Record<string, string>> = {
  natureParticles: 'particleNature',
  actionParticles: 'particleImpact',
};

/** The element type of an effect type; every other name is its own. */
export const elementTypeOf = (type: string): string => ELEMENT_TYPES[type] ?? type;

/** The effect type of an element type; every other name is its own. */
export const effectTypeOf = (type: string): string =>
  Object.keys(ELEMENT_TYPES).find((k) => ELEMENT_TYPES[k] === type) ?? type;

/** Whether `type`, of an effect or of its element, has an icon (`effectIcons.tsx`). */
export const hasEffectIcon = (type: string): boolean =>
  EFFECT_TOOLS.some((t) => t.type === type || elementTypeOf(t.type) === type);
