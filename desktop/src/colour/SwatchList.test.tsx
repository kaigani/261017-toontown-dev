// The swatch list's gestures and keys (M7 design note 3 §3.3; ruling G-25 items 3 to 5): the swatch dragged is the one
// pressed, whatever the list becomes meanwhile; a swatch gone at the release sends nothing; a release outside the list
// cancels, with no drop mark while the pointer is out; Delete on the focused list deletes the current swatch.
import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type { Swatch } from './colourModel';
import { SwatchList } from './SwatchList';
import { ROW_HEIGHT } from './swatchLayout';

afterEach(cleanup);

const swatch = (id: string): Swatch => ({
  colourId: id,
  name: id,
  kind: 'solid',
  deformable: false,
  values: { sty: { rgba: '#FF0000FF' } },
});

function mount(ids: string[], currentId: string | null = null) {
  const calls = { choose: vi.fn(), edit: vi.fn(), move: vi.fn(), del: vi.fn() };
  const list = (now: string[]) => (
    <SwatchList
      swatches={now.map(swatch)}
      currentId={currentId}
      namesShown
      background={() => null}
      onChoose={(s) => void calls.choose(s.colourId)}
      onEdit={(s) => void calls.edit(s.colourId)}
      onMove={(s, i) => void calls.move(s.colourId, i)}
      onDelete={calls.del}
    />
  );
  const r = render(list(ids));
  const box = r.getByRole('listbox');
  // jsdom lays nothing out: the list's rectangle, 100 wide and five rows tall at (10, 20).
  box.getBoundingClientRect = () => new DOMRect(10, 20, 100, 5 * ROW_HEIGHT);
  const el = (id: string) => {
    const e = document.querySelector(`[data-tt-id="colour.swatch.${id}"]`);
    if (!(e instanceof HTMLElement)) throw new Error(`no swatch ${id}`);
    return e;
  };
  const row = (i: number) => ({ clientX: 30, clientY: 20 + i * ROW_HEIGHT + 4 });
  const marked = () => document.querySelector('.drop-target')?.getAttribute('data-tt-label') ?? null;
  const send = (what: 'pointerDown' | 'pointerMove' | 'pointerUp', on: Element, at: object) => {
    act(() => {
      fireEvent[what](on, { button: 0, ...at });
    });
  };
  return {
    ...calls,
    box,
    el,
    row,
    marked,
    send,
    show: (now: string[]) => {
      r.rerender(list(now));
    },
  };
}

describe('a swatch drag', () => {
  it('moves the swatch pressed, also when the list changed during the drag (item 3)', () => {
    const t = mount(['a', 'b', 'c']);
    t.send('pointerDown', t.el('b'), t.row(1));
    t.send('pointerMove', t.el('b'), t.row(2));
    // An agent moves a to the end: b is now first.
    t.show(['b', 'c', 'a']);
    t.send('pointerUp', t.el('b'), t.row(2));
    expect(t.move.mock.calls).toEqual([['b', 2]]);
    expect(t.choose).not.toHaveBeenCalled();
  });

  it('a click stays a click on the swatch pressed when the list changed under it', () => {
    const t = mount(['a', 'b', 'c']);
    t.send('pointerDown', t.el('b'), t.row(1));
    t.show(['b', 'c', 'a']);
    t.send('pointerUp', t.el('b'), t.row(1));
    expect(t.choose.mock.calls).toEqual([['b']]);
    expect(t.move).not.toHaveBeenCalled();
  });

  it('a swatch gone at the release sends nothing, and the next press starts clean', () => {
    const t = mount(['a', 'b', 'c']);
    t.send('pointerDown', t.el('b'), t.row(1));
    t.send('pointerMove', t.el('b'), t.row(2));
    t.show(['a', 'c']);
    // The row went with its capture: the release lands on what is under the pointer.
    t.send('pointerUp', t.el('c'), t.row(1));
    expect(t.move).not.toHaveBeenCalled();
    expect(t.choose).not.toHaveBeenCalled();
    t.send('pointerMove', t.el('a'), t.row(0));
    expect(t.marked()).toBeNull();
  });

  it('a release outside the list cancels, on every side, and the mark goes while outside (item 4)', () => {
    const out = [
      { clientX: 30, clientY: 20 + 5 * ROW_HEIGHT },
      { clientX: 30, clientY: 19 },
      { clientX: 9, clientY: 20 + 2 * ROW_HEIGHT + 4 },
      { clientX: 110, clientY: 20 + 2 * ROW_HEIGHT + 4 },
    ];
    for (const at of out) {
      const t = mount(['a', 'b', 'c']);
      t.send('pointerDown', t.el('a'), t.row(0));
      t.send('pointerMove', t.el('a'), t.row(2));
      expect(t.marked()).toBe('c');
      t.send('pointerMove', t.el('a'), at);
      expect(t.marked()).toBeNull();
      t.send('pointerUp', t.el('a'), at);
      expect(t.move).not.toHaveBeenCalled();
      expect(t.choose).not.toHaveBeenCalled();
      cleanup();
    }
    // The control: the same drag released inside moves.
    const t = mount(['a', 'b', 'c']);
    t.send('pointerDown', t.el('a'), t.row(0));
    t.send('pointerMove', t.el('a'), out[0] ?? {});
    t.send('pointerUp', t.el('a'), t.row(2));
    expect(t.move.mock.calls).toEqual([['a', 2]]);
  });
});

describe("the list's keys (item 5)", () => {
  it('Delete deletes the current swatch and is the list’s alone; with a modifier it is not', () => {
    const t = mount(['a', 'b'], 'b');
    // `fireEvent` answers false when the event's default was prevented: the window's shortcuts then leave it.
    expect(fireEvent.keyDown(t.box, { key: 'Delete' })).toBe(false);
    expect(t.del).toHaveBeenCalledTimes(1);
    expect(fireEvent.keyDown(t.box, { key: 'Delete', ctrlKey: true })).toBe(true);
    expect(t.del).toHaveBeenCalledTimes(1);
  });

  it('with no current swatch Delete does nothing, and does not reach the drawing', () => {
    const t = mount(['a', 'b']);
    expect(fireEvent.keyDown(t.box, { key: 'Delete' })).toBe(false);
    expect(t.del).not.toHaveBeenCalled();
  });
});
