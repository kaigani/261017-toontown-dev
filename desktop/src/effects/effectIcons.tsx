// The effect types as the window names and draws them (06 §2.5, §2.7; M7 C7.2b, design note 5 §3, §4): one icon for each,
// in the Effect tools palette and on the Timeline's rows. Strokes of the text's colour, told apart by shape alone.
import type { ReactNode } from 'react';

const SHAPES: Readonly<Record<string, ReactNode>> = {
  // Two halves of a disc.
  colourTransform: (
    <>
      <circle cx="8" cy="8" r="5.5" />
      <path d="M8 2.5a5.5 5.5 0 0 1 0 11z" fill="currentColor" />
    </>
  ),
  // A frame that cuts a shape.
  clipping: (
    <>
      <path d="M5 1v10h10" />
      <path d="M1 5h10v10" />
    </>
  ),
  // A square over its shadow.
  dropShadow: (
    <>
      <path d="M5.5 14h8.5V5.5h-2.500v6H5.500z" fill="currentColor" />
      <rect x="2" y="2" width="9" height="9" />
    </>
  ),
  // A dot that fades out.
  blur: (
    <>
      <circle cx="8" cy="8" r="2" fill="currentColor" />
      <circle cx="8" cy="8" r="4.2" strokeDasharray="1.5 1.5" />
      <circle cx="8" cy="8" r="6.5" strokeDasharray="1 2.5" />
    </>
  ),
  // A wave that dies down.
  shake: <path d="M1 8l2-6 3 11 3-8 2 5 1.5-2.500h2.5" />,
};

export function EffectIcon({ type, dim = false }: { type: string; dim?: boolean }) {
  const shape = SHAPES[type];
  if (!shape) return null;
  return (
    <svg
      className={dim ? 'effect-icon dim' : 'effect-icon'}
      viewBox="0 0 16 16"
      width="14"
      height="14"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      aria-hidden="true"
    >
      {shape}
    </svg>
  );
}
