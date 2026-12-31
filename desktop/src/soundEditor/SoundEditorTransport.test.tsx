// The sound element editor's transports and scrubbing (07 §9.2 to §9.4; M8 C8.1b): the element's Play from the
// current frame with Loop and its Stop, the indicator following what the kernel says is heard (read while it plays),
// the current-sound transport's Rewind and Play Sound from the pointer, and a scrubbing drag that sends each new
// position at once.
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';

afterEach(cleanup);

const STATE = {
  ...NO_PROJECT_STATE,
  project: {
    id: 'pr_1',
    name: 'Walk',
    path: '/p/Walk.animpkg',
    dirty: false,
    globalLibraryDirty: false,
    readOnly: false,
  },
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

const PLACEMENT = {
  placementId: 'pl_1',
  elementId: 'el_s',
  assetName: 'line1.wav',
  startFrame: 1,
  stopFrame: 60,
  naturalEndFrame: 60,
  inPoint: 0,
  outPoint: 2.5,
  loops: 1,
  volume: 0,
  envelope: [],
  hasLipSync: false,
  missing: false,
};

type Editor = Record<string, unknown>;

function panel(editor: Editor): { h: ScriptedHost; editor: Editor } {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_s', currentFrame: 1 }),
    'sound.editor.state.get': () => ok({ ...editor }),
    'sound.placement.list': () => ok({ placements: [PLACEMENT], streamed: false }),
    'element.get': () => ok({ id: 'el_s', name: 'Dialogue', elementType: 'sound' }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="soundEditor" />
    </HostProvider>,
  );
  return { h, editor };
}

const base = (): Editor => ({
  open: true,
  elementId: 'el_s',
  selectedPlacementId: 'pl_1',
  currentFrame: 3,
  zoom: 50,
  scrubbing: false,
  loop: true,
  dirty: false,
  pointer: 0,
  pointerFrame: 1,
  playing: null,
});

const el = <T extends Element>(id: string, kind: new () => T): T => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof kind)) throw new Error(`no ${id}`);
  return e;
};
const none = (id: string) => document.querySelector(`[data-tt-id="${id}"]`) === null;
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

describe("the sound element editor's Import (07 §9.7, §4.2 rule 3)", () => {
  it('imports the chosen file into this element at its current frame, else the first free frame after it', async () => {
    const { h } = panel(base());
    h.picked = 'C:/s/take.wav';
    const button = await waitFor(() => {
      const b = el('soundEditor.import', HTMLButtonElement);
      expect(b.disabled).toBe(false);
      return b;
    });
    fireEvent.click(button);
    await waitFor(() => {
      expect(sent(h, 'sound.import')).toEqual([
        { elementId: 'el_s', frame: 3, onOverlap: 'nextFree', path: 'C:/s/take.wav' },
      ]);
    });
  });
});

describe("the sound element editor's transports", () => {
  it('Play plays the element from the current frame with Loop; while it plays the indicator follows; Stop stops', async () => {
    const { h, editor } = panel(base());
    const play = await waitFor(() => {
      const b = el('soundEditor.play', HTMLButtonElement);
      expect(b.disabled).toBe(false);
      return b;
    });
    fireEvent.click(play);
    await waitFor(() => {
      expect(sent(h, 'sound.play')).toEqual([{ elementId: 'el_s', fromFrame: 3, loop: true }]);
    });
    // The kernel answers that it plays: the panel reads the editor again at its notice, then while it plays.
    editor['playing'] = { playbackId: 'sound-playback-1', kind: 'element', frame: 5, time: 0.17 };
    editor['currentFrame'] = 5;
    h.event('shell.soundEditor', { open: true, elementId: 'el_s', editorId: 'sound-editor-1' });
    await waitFor(() => {
      expect(el('soundEditor.currentFrame', HTMLElement).dataset['ttValue']).toBe('5');
    });
    expect(none('soundEditor.play')).toBe(true);
    // No notice: the poll sees the indicator move on.
    editor['currentFrame'] = 7;
    await waitFor(() => {
      expect(el('soundEditor.currentFrame', HTMLElement).dataset['ttValue']).toBe('7');
    });
    fireEvent.click(el('soundEditor.stop', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'sound.stop')).toEqual([{ playbackId: 'sound-playback-1' }]);
    });
    editor['playing'] = null;
    await waitFor(() => {
      expect(none('soundEditor.stop')).toBe(true);
      expect(none('soundEditor.play')).toBe(false);
    });
    // Once stopped, the panel stops reading.
    const reads = h.sent.filter((s) => s.command === 'sound.editor.state.get').length;
    await new Promise((r) => setTimeout(r, 150));
    expect(h.sent.filter((s) => s.command === 'sound.editor.state.get').length).toBe(reads);
  });

  it('Rewind puts the pointer at the in-point; Play Sound plays the placement from the pointer', async () => {
    const editor: Editor = { ...base(), pointer: 0.125, pointerFrame: 4 };
    const { h } = panel(editor);
    await waitFor(() => {
      expect(el('soundEditor.pointer', HTMLElement).dataset['ttValue']).toBe('0.125');
    });
    fireEvent.click(el('soundEditor.rewind', HTMLButtonElement));
    fireEvent.click(el('soundEditor.playSound', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'sound.editor.state.set')).toEqual([{ pointer: 0 }]);
      expect(sent(h, 'sound.play')).toEqual([{ placementId: 'pl_1', fromFrame: 4 }]);
    });
    editor['playing'] = { playbackId: 'sound-playback-2', kind: 'placement', frame: 4, time: 0.13 };
    h.event('shell.soundEditor', { open: true, elementId: 'el_s', editorId: 'sound-editor-1' });
    await waitFor(() => {
      expect(none('soundEditor.playSound')).toBe(true);
    });
    fireEvent.click(el('soundEditor.stopSound', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'sound.stop')).toEqual([{ playbackId: 'sound-playback-2' }]);
    });
  });

  it('with Scrubbing on, a drag of the indicator or the pointer sends each new position during the drag', async () => {
    const editor = { ...base(), scrubbing: true };
    const { h } = panel(editor);
    const frames = await waitFor(() => el('soundEditor.elementPanel', HTMLCanvasElement));
    // The frame ruler (16 px a frame at zoom 50): frames 3, 4 and 5 while the button is held.
    fireEvent.pointerDown(frames, { button: 0, pointerId: 1, clientX: 40, clientY: 5 });
    fireEvent.pointerMove(frames, { pointerId: 1, clientX: 56, clientY: 5 });
    fireEvent.pointerMove(frames, { pointerId: 1, clientX: 60, clientY: 5 });
    fireEvent.pointerMove(frames, { pointerId: 1, clientX: 72, clientY: 5 });
    await waitFor(() => {
      expect(sent(h, 'sound.editor.state.set')).toEqual([{ currentFrame: 4 }, { currentFrame: 5 }]);
    });
    fireEvent.pointerUp(frames, { pointerId: 1, clientX: 72, clientY: 5 });
    // The seconds ruler (160 px a second): the pointer, clamped to the kept range.
    const source = el('soundEditor.sourcePanel', HTMLCanvasElement);
    fireEvent.pointerDown(source, { button: 0, pointerId: 2, clientX: 40, clientY: 5 });
    fireEvent.pointerMove(source, { pointerId: 2, clientX: 80, clientY: 5 });
    fireEvent.pointerMove(source, { pointerId: 2, clientX: 1000, clientY: 5 });
    await waitFor(() => {
      expect(sent(h, 'sound.editor.state.set').slice(-2)).toEqual([{ pointer: 0.5 }, { pointer: 2.5 }]);
    });
    fireEvent.pointerUp(source, { pointerId: 2, clientX: 1000, clientY: 5 });
  });

  it('with Scrubbing off, the indicator is set at the release only', async () => {
    const { h } = panel(base());
    const frames = await waitFor(() => el('soundEditor.elementPanel', HTMLCanvasElement));
    fireEvent.pointerDown(frames, { button: 0, pointerId: 1, clientX: 40, clientY: 5 });
    fireEvent.pointerMove(frames, { pointerId: 1, clientX: 72, clientY: 5 });
    await new Promise((r) => setTimeout(r, 50));
    expect(sent(h, 'sound.editor.state.set')).toEqual([]);
    fireEvent.pointerUp(frames, { pointerId: 1, clientX: 72, clientY: 5 });
    await waitFor(() => {
      expect(sent(h, 'sound.editor.state.set')).toEqual([{ currentFrame: 5 }]);
    });
  });
});
