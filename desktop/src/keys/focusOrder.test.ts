// Previous / Next Element follows the focus (04 lines 862 to 863; ruling E-82 item 7); the sheet's title names the
// scene (04 line 805; E-82 item 6).
import { afterEach, describe, expect, it } from 'vitest';

import { panelTitle } from '../panels/catalogue';
import { focusedView } from './focusOrder';

afterEach(() => {
  document.body.innerHTML = '';
});

function inPanel(className: string): HTMLElement {
  const panel = document.createElement('div');
  panel.className = className;
  const inner = document.createElement('canvas');
  panel.appendChild(inner);
  document.body.appendChild(panel);
  return inner;
}

describe('the focused view Previous / Next Element follows (reported to the kernel)', () => {
  it('is the Timeline or the Exposure Sheet when the focus is in one, else neither', () => {
    expect(focusedView(inPanel('timeline-panel'))).toBe('timeline');
    expect(focusedView(inPanel('xsheet-panel'))).toBe('xsheet');
    expect(focusedView(inPanel('history-panel'))).toBeNull();
    expect(focusedView(null)).toBeNull();
  });
});

describe("the panels' titles", () => {
  it('the Exposure Sheet names the current scene; other panels do not', () => {
    expect(panelTitle('xsheet', 'Scene-1')).toBe('Exposure sheet: Scene-1');
    expect(panelTitle('xsheet', null)).toBe('Exposure sheet');
    expect(panelTitle('timeline', 'Scene-1')).toBe('Timeline');
  });
});
