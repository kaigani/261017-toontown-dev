// Which Properties page a person's own selection brings forward: one rule (rulings F-101 item 2 and F-102 item 6). The
// Properties panel's page otherwise changes only by a click on its tab (no earlier note or ruling sets a rule for it).
// - A person's motion point selection (a Motion tool click, Previous / Next Motion Point; 05 line 449: "Click a motion
//   point → select it (its properties are shown, §9.4)") asks for the Motion point page.
// - Select Current Camera (05 line 480: the camera selected in the views and the Timeline, its properties shown) makes
//   the camera the current element and asks for the Element page, where the current camera's fields are (05 §12.3).
// - A person's click on a node in a view (05 line 396: "Selecting a node in a view selects it in the Timeline and shows
//   its properties"; ruling F-138 item 2) makes the node current (the kernel's `scene_gesture::view_selection`) and asks
//   for the Element page, as Select Current Camera does. A rubber band selects without making a node current and asks
//   for nothing.
// - A person's creation of an effect, by any route (06 §2.5; ruling G-47 item 10), makes the effect current and asks for
//   the Element page, its parameters' page. `makeActions` sends every command of a person, so the rule is there.
// A visible Properties panel shows the page asked for, in whichever window it stands: a palette or a view may float. Any other selection, and every agent's selection (only the
// kernel's events reach the window), asks for nothing: the panel keeps the page the person chose.

import type { EngineApi } from '../ipc/engine';

export const PROPERTIES_PAGE_EVENT = 'tt-properties-page';

/** The pages a selection may ask for. */
export type SelectionPage = 'motionPoint' | 'element';

/** Asks a visible Properties panel to show `page`: this window's at once, another window's through the host. */
export function showPropertiesPage(page: SelectionPage, engine?: Pick<EngineApi, 'propertiesPage'>): void {
  if (typeof window === 'undefined') return;
  window.dispatchEvent(new CustomEvent(PROPERTIES_PAGE_EVENT, { detail: page }));
  engine?.propertiesPage?.(page).catch(() => undefined);
}

/** Whether a gesture commit's answer (`{commands: [{commandId}]}`) selected a motion point. */
export function selectedMotionPoint(result: unknown): boolean {
  const commands = (result as { commands?: unknown } | null)?.commands;
  return (
    Array.isArray(commands) &&
    commands.some((c) => (c as { commandId?: unknown } | null)?.commandId === 'anim.path.point.select')
  );
}

/** Whether a gesture commit's answer made a node current (a view's click selecting it, F-138 item 2). */
export function madeNodeCurrent(result: unknown): boolean {
  const commands = (result as { commands?: unknown } | null)?.commands;
  return (
    Array.isArray(commands) &&
    commands.some((c) => (c as { commandId?: unknown } | null)?.commandId === 'element.current.set')
  );
}
