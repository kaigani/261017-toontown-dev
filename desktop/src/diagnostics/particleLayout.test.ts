// The layout check's wait for a block's type on the Element page of Properties (M7 ruling G-69 item 4). Every change
// of the arrangement rebuilds the dock and Properties mounts again on its first page; here the panel is rebuilt after
// the page was chosen, as on the macOS runner in run 52809834970, where all twelve rows waited for the button.
import { afterEach, describe, expect, it } from 'vitest';
import { REFUSED_FRAME, SUPPLIED_ROWS, typePressed } from './particleLayout';

/** A Properties panel on `page`; its Element page shows the snow block, its tab chooses the page. */
function mount(page: 'toolOptions' | 'element', onChoose: () => void): HTMLElement {
  const panel = document.createElement('div');
  panel.dataset['ttId'] = 'properties';
  const tab = document.createElement('button');
  tab.dataset['ttId'] = 'properties.page.element';
  tab.setAttribute('aria-selected', String(page === 'element'));
  tab.addEventListener('click', onChoose);
  panel.append(tab);
  if (page === 'element') {
    const type = document.createElement('button');
    type.dataset['ttId'] = 'properties.effect.type.snow';
    type.setAttribute('aria-pressed', 'true');
    panel.append(type);
  }
  document.body.append(panel);
  return panel;
}

afterEach(() => {
  document.body.replaceChildren();
});

describe('the wait for a type to be pressed', () => {
  it('chooses the Element page again when the dock is rebuilt after the page was chosen', async () => {
    // The panel the check chose the page on, and the rebuild that follows: a panel on its first page.
    let panel: HTMLElement = mount('element', () => undefined);
    panel.remove();
    const choose = () => {
      panel.remove();
      panel = mount('element', () => undefined);
    };
    panel = mount('toolOptions', choose);
    const pressed = await typePressed('snow');
    expect(pressed.getAttribute('data-tt-id')).toBe('properties.effect.type.snow');
    expect(panel.isConnected).toBe(true);
  }, 3_000);

  it('leaves the page alone when the panel shows it', async () => {
    let chosen = 0;
    mount('element', () => (chosen += 1));
    await typePressed('snow');
    expect(chosen).toBe(0);
  });
});

describe('the rows whose page is given other facts (ruling G-70 item 5)', () => {
  it('each moves the page to a frame other than the one the row before left', () => {
    let left: number = REFUSED_FRAME;
    for (const { name, frames } of SUPPLIED_ROWS) {
      const last = frames[frames.length - 1];
      expect(last, name).not.toBe(left);
      left = last ?? left;
    }
  });
});
