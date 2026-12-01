// Previous / Next Element follows the focus (04 lines 862 to 863; M5 C5.2b round 1, ruling E-82 item 7): the window
// reports which view holds the keyboard focus (a sensor fact, with the text focus), and the kernel completes a key bound
// to `element.current.move` with its order open from it: the Timeline's order while the Timeline has the focus, the
// Exposure Sheet's columns while the sheet has it. A person's key and an agent's `key` take that one completion.

/** The view that holds the keyboard focus: the Timeline, the Exposure Sheet, or neither. */
export function focusedView(active: Element | null): 'timeline' | 'xsheet' | null {
  if (!active) return null;
  if (active.closest('.timeline-panel')) return 'timeline';
  if (active.closest('.xsheet-panel')) return 'xsheet';
  return null;
}
