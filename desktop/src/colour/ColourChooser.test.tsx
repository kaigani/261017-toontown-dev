// M7 design note 3 §4.4: the chooser for colour fields. It holds a draft and hands its field one colour, at OK or at a
// close by a press outside, when the draft differs from the field's colour; Cancel and Escape hand nothing, and Escape
// closes the chooser only, not a dialog it sits in; a field without alpha shows no Alpha and gets #RRGGBB.
import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { Dialog } from '../shell/dialogs';
import { ColourChooserButton } from './ColourChooser';

afterEach(cleanup);

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const open = () => document.querySelector('[data-tt-id="colourChooser"]') !== null;
function component(axis: string, value: number) {
  const f = el(`colourChooser.field.${axis}`);
  const input = f instanceof HTMLInputElement ? f : f.querySelector('input');
  if (!input) throw new Error(`no field ${axis}`);
  act(() => {
    fireEvent.change(input, { target: { value: String(value) } });
  });
  act(() => {
    fireEvent.keyDown(input, { key: 'Enter' });
  });
}

function Field(props: {
  initial: string;
  alpha: boolean;
  onPick: (t: string) => void;
  onOuterEscape?: () => void;
}) {
  const [value, setValue] = useState(props.initial);
  return (
    <div
      onKeyDown={(e) => {
        if (e.key === 'Escape') props.onOuterEscape?.();
      }}
    >
      <span data-tt-id="field.text">{value}</span>
      <ColourChooserButton
        id="field.chooser"
        value={value}
        alpha={props.alpha}
        label="Tint"
        onPick={(t) => {
          setValue(t);
          props.onPick(t);
        }}
      />
      <button type="button" data-tt-id="elsewhere">
        elsewhere
      </button>
    </div>
  );
}

describe('the colour chooser (design note 3 §4.4)', () => {
  it('hands one colour at OK, from its draft, and the chip shows it', () => {
    const onPick = vi.fn();
    render(<Field initial="#FF0000FF" alpha onPick={onPick} />);
    act(() => {
      el('field.chooser').click();
    });
    expect(open()).toBe(true);
    component('r', 0);
    component('g', 128);
    component('a', 64);
    expect(onPick).not.toHaveBeenCalled();
    act(() => {
      el('colourChooser.ok').click();
    });
    expect(onPick.mock.calls).toEqual([['#00800040']]);
    expect(open()).toBe(false);
    expect(el('field.chooser').title).toBe('Tint: #00800040');
  });

  it('Cancel and Escape hand nothing; Escape does not reach the dialog around it', () => {
    const onPick = vi.fn();
    const outer = vi.fn();
    render(<Field initial="#FF0000FF" alpha onPick={onPick} onOuterEscape={outer} />);
    act(() => {
      el('field.chooser').click();
    });
    component('g', 255);
    act(() => {
      el('colourChooser.cancel').click();
    });
    act(() => {
      el('field.chooser').click();
    });
    component('g', 255);
    act(() => {
      fireEvent.keyDown(el('colourChooser.field.g').querySelector('input') ?? el('colourChooser.field.g'), {
        key: 'Escape',
      });
    });
    expect(open()).toBe(false);
    expect(outer).not.toHaveBeenCalled();
    expect(onPick).not.toHaveBeenCalled();
  });

  it('in a dialog, Escape closes the chooser only, wherever the focus is; the next Escape is the dialog’s', () => {
    const onPick = vi.fn();
    const onCancel = vi.fn();
    render(
      <Dialog id="outer" title="Outer" onCancel={onCancel} onSubmit={() => undefined} submitLabel="OK">
        <Field initial="#FF0000FF" alpha onPick={onPick} />
      </Dialog>,
    );
    for (const where of ['field.chooser', 'colourChooser.axis.s', 'body'] as const) {
      act(() => {
        el('field.chooser').click();
      });
      component('g', 255);
      const at = where === 'body' ? document.body : el(where);
      at.focus();
      act(() => {
        fireEvent.keyDown(at, { key: 'Escape' });
      });
      expect(open(), where).toBe(false);
      expect(onCancel, where).not.toHaveBeenCalled();
    }
    expect(onPick).not.toHaveBeenCalled();
    // The focus came back to the chip, inside the dialog.
    act(() => {
      el('field.chooser').click();
    });
    el('colourChooser.ok').focus();
    act(() => {
      fireEvent.keyDown(el('colourChooser.ok'), { key: 'Escape' });
    });
    expect(document.activeElement).toBe(el('field.chooser'));
    act(() => {
      fireEvent.keyDown(el('field.chooser'), { key: 'Escape' });
    });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it('the previous chip goes back to the field’s colour; a field with none has nothing to go back to', () => {
    const onPick = vi.fn();
    render(<Field initial="#FF0000FF" alpha onPick={onPick} />);
    act(() => {
      el('field.chooser').click();
    });
    component('g', 255);
    act(() => {
      el('colourChooser.previousChip').click();
    });
    expect(el('colourChooser.newChip').style.background).toContain('rgba(255, 0, 0');
    act(() => {
      el('colourChooser.ok').click();
    });
    expect(onPick).not.toHaveBeenCalled();
    cleanup();
    render(<Field initial="" alpha onPick={onPick} />);
    act(() => {
      el('field.chooser').click();
    });
    expect((el('colourChooser.previousChip') as HTMLButtonElement).disabled).toBe(true);
  });

  it('a press outside closes it with the draft; a draft equal to the field hands nothing', () => {
    const onPick = vi.fn();
    render(<Field initial="#FF0000FF" alpha onPick={onPick} />);
    act(() => {
      el('field.chooser').click();
    });
    component('b', 255);
    component('b', 0);
    act(() => {
      el('colourChooser.ok').click();
    });
    expect(onPick).not.toHaveBeenCalled();
    act(() => {
      el('field.chooser').click();
    });
    component('b', 255);
    // A press inside the chooser keeps it open.
    act(() => {
      fireEvent.pointerDown(el('colourChooser.newChip'));
    });
    expect(open()).toBe(true);
    act(() => {
      fireEvent.pointerDown(el('elsewhere'));
    });
    expect(open()).toBe(false);
    expect(onPick.mock.calls).toEqual([['#FF00FFFF']]);
  });

  it('a field without alpha shows no Alpha and gets #RRGGBB; a field with no colour starts from black', () => {
    const onPick = vi.fn();
    render(<Field initial="" alpha={false} onPick={onPick} />);
    expect(el('field.chooser').title).toBe('Tint: none');
    act(() => {
      el('field.chooser').click();
    });
    expect(document.querySelector('[data-tt-id="colourChooser.field.a"]')).toBeNull();
    expect(
      (
        el('colourChooser.field.r').querySelector('input') ??
        (el('colourChooser.field.r') as HTMLInputElement)
      ).value,
    ).toBe('0');
    // OK on the starting black hands it: the field had no colour.
    act(() => {
      el('colourChooser.ok').click();
    });
    expect(onPick.mock.calls).toEqual([['#000000']]);
  });
});
