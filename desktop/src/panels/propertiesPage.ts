// Which Properties page a person's own selection brings forward (05 line 449: "Click a motion point → select it (its
// properties are shown, §9.4)"; ruling F-101 item 2). The Properties panel's page otherwise changes only by a click on
// its tab (no earlier note or ruling sets a rule for it). When the person selects a motion point (a Motion tool click,
// Previous / Next Motion Point), the window asks for the Motion point page; a visible Properties panel shows it. An
// agent's selection asks for nothing.

export const PROPERTIES_PAGE_EVENT = 'tt-properties-page';

/** Asks a visible Properties panel to show `page`. */
export function showPropertiesPage(page: 'motionPoint'): void {
  if (typeof window === 'undefined') return;
  window.dispatchEvent(new CustomEvent(PROPERTIES_PAGE_EVENT, { detail: page }));
}

/** Whether a gesture commit's answer (`{commands: [{commandId}]}`) selected a motion point. */
export function selectedMotionPoint(result: unknown): boolean {
  const commands = (result as { commands?: unknown } | null)?.commands;
  return (
    Array.isArray(commands) &&
    commands.some((c) => (c as { commandId?: unknown } | null)?.commandId === 'anim.path.point.select')
  );
}
