// The Animation tools palette's buttons (05 §5.0; M6 C6.1, design note 4 §3.3): the scene tools in 05's order. A tool with
// an owner is shown disabled and says which checkpoint brings it (ruling F-2).

export const ANIMATION_TOOLS: readonly { tool: string; label: string; owner?: string }[] = [
  { tool: 'select', label: 'Select' },
  { tool: 'transform', label: 'Transform' },
  { tool: 'record', label: 'Motion recording' },
  { tool: 'rotate', label: 'Rotate' },
  { tool: 'skew', label: 'Skew' },
  { tool: 'scale', label: 'Scale' },
  { tool: 'motion', label: 'Motion' },
  // The bone tools (05 §13.4; M6 C6.3b, design note 13 §2), in 05's order; they act in the Camera view.
  { tool: 'boneCreate', label: 'Bone creator' },
  { tool: 'boneSetup', label: 'Bone setup' },
  { tool: 'boneManipulate', label: 'Bone manipulator' },
  { tool: 'boneInverse', label: 'Natural movement (inverse)' },
  { tool: 'boneForward', label: 'Natural movement (forward)' },
  { tool: 'boneInfluence', label: 'Bone influence' },
  { tool: 'boneParent', label: 'Bone parent' },
];
