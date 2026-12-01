// The Exposure Sheet's read model: answers parsed as the kernel gives them (04 §17.2), wrong shapes refused or left out,
// and what a cell shows (04 §12.3, §12.4).
import { describe, expect, it } from 'vitest';

import { cellText, parseSheet } from './model';

const answer = {
  sceneId: 'sc_1',
  rev: 7,
  sceneLength: 48,
  from: 1,
  to: 12,
  columns: [
    {
      elementId: 'el_bob',
      name: 'Bob',
      elementType: 'drawing',
      visible: true,
      exposures: [
        { drawing: '1', drawingId: 'dr_1', from: 1, to: 3, continues: 'before' },
        { drawing: '2', drawingId: 'dr_2', from: 4, to: 6 },
        { drawing: 'x', drawingId: 3, from: 7, to: 8 },
      ],
      notes: [
        { frame: 2, text: 'ease' },
        { frame: 'bad', text: 'no' },
      ],
    },
    {
      elementId: 'el_dlg',
      name: 'Dialogue',
      elementType: 'sound',
      visible: true,
      clips: [{ clipId: 'sp_1', file: 'hi.wav', from: 1, to: 8 }],
    },
    { elementId: 'el_notes', name: 'Notes', elementType: 'annotation', visible: false },
    { elementId: 7 },
  ],
};

describe('the Exposure Sheet read model', () => {
  it('parses the kernel answer, leaving out entries of the wrong shape', () => {
    const s = parseSheet(answer);
    expect(s).not.toBeNull();
    if (!s) return;
    expect(s.columns.map((c) => c.elementId)).toEqual(['el_bob', 'el_dlg', 'el_notes']);
    const bob = s.columns[0];
    expect(bob?.runs.map((r) => r.drawing)).toEqual(['1', '2']);
    expect(bob?.runs[0]?.continues).toBe('before');
    expect(bob?.notes.get(2)).toBe('ease');
    expect(bob?.notes.size).toBe(1);
    expect(s.columns[1]?.clips[0]?.file).toBe('hi.wav');
    expect(s.columns[2]?.visible).toBe(false);
  });

  it('refuses an answer of the wrong shape', () => {
    expect(parseSheet(null)).toBeNull();
    expect(parseSheet({ ...answer, rev: 'x' })).toBeNull();
    expect(parseSheet({ ...answer, columns: {} })).toBeNull();
  });

  it('shows a label at a run’s first frame and a hold below it, by the display options', () => {
    const s = parseSheet(answer);
    const bob = s?.columns[0];
    if (!bob) throw new Error('no column');
    const plain = { exposureText: false, elementNames: false };
    // The first run continues from before the window: its first frame in the window is a hold.
    expect(cellText(bob, 1, plain)).toEqual({ kind: 'hold', text: '1' });
    expect(cellText(bob, 4, plain)).toEqual({ kind: 'label', text: '2' });
    expect(cellText(bob, 5, plain)).toEqual({ kind: 'hold', text: '2' });
    expect(cellText(bob, 5, { exposureText: true, elementNames: false })).toEqual({
      kind: 'label',
      text: '2',
    });
    expect(cellText(bob, 4, { exposureText: false, elementNames: true })).toEqual({
      kind: 'label',
      text: 'Bob-2',
    });
    expect(cellText(bob, 9, plain)).toEqual({ kind: 'blank' });
  });
});
