// Cut Special on pegs or elements (05 §15: "chooses which channels to cut from the selected pegs or elements (the keys
// of those channels are copied, then removed)"; design note 10 §7). The dialog's model. Pure.

import { effectChannelLabel } from '../effects/effectModel';

/** The channel order of the dialog: the transform channels in the kernel's order (`TRANSFORM_CHANNELS`), then a
 *  camera's and the rest by name. */
const ORDER = ['position', 'velocity', 'pivot.x', 'pivot.y', 'rotation', 'scale.x', 'scale.y', 'skew', 'fov'];

const LABELS: Record<string, string> = {
  position: 'Position (the motion path)',
  velocity: 'Velocity',
  'pivot.x': 'Pivot X',
  'pivot.y': 'Pivot Y',
  rotation: 'Rotation',
  'scale.x': 'Scale X',
  'scale.y': 'Scale Y',
  skew: 'Skew',
  fov: 'Field of view',
};

/** A channel's label in the dialog: an effect's parameter by its page's words, the name when there are none. */
export function channelLabel(channel: string): string {
  return LABELS[channel] ?? effectChannelLabel(channel) ?? channel;
}

/** The channels keyed on the selected nodes, from each node's `anim.key.list` answer, in the dialog's order. */
export function keyedChannels(answers: readonly unknown[]): string[] {
  const seen = new Set<string>();
  for (const a of answers) {
    const keys = (a as { keys?: unknown } | null)?.keys;
    if (!Array.isArray(keys)) continue;
    for (const k of keys) {
      const channels = (k as { channels?: unknown } | null)?.channels;
      if (!Array.isArray(channels)) continue;
      for (const c of channels) if (typeof c === 'string') seen.add(c);
    }
  }
  const rank = (c: string) => {
    const i = ORDER.indexOf(c);
    return i < 0 ? ORDER.length : i;
  };
  return [...seen].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

/** Whether Cut Special acts in the staging context, as the kernel resolves the clipboard commands' context
 *  (`resolve_edit_context`): the selection read's context is staging, except in the Camera view with the drawing
 *  tools chosen, where the clipboard commands act on the drawing (SI-148, D-87). */
export function stagingCut(
  selectionContext: unknown,
  focusedPanel: string | null,
  sceneFamily: boolean,
): boolean {
  return selectionContext === 'staging' && !(focusedPanel === 'cameraView' && !sceneFamily);
}
