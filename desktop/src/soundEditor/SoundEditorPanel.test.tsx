// The sound element editor panel (07 §9; M8 design note 6): the empty state's Edit Current Sound, the fields and
// their commands, Streamed, OK, and Cancel's discard prompt on a dirty copy.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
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
  stopFrame: 8,
  naturalEndFrame: 60,
  inPoint: 0,
  outPoint: 2.5,
  loops: 1,
  volume: -3,
  envelope: [],
  hasLipSync: false,
  missing: true,
};

function panel(open: boolean, dirty = false): ScriptedHost {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_s', currentFrame: 1 }),
    'sound.editor.state.get': () =>
      ok(
        open
          ? {
              open: true,
              elementId: 'el_s',
              selectedPlacementId: 'pl_1',
              currentFrame: 3,
              zoom: 50,
              scrubbing: false,
              loop: false,
              dirty,
            }
          : {
              open: false,
              elementId: null,
              selectedPlacementId: null,
              currentFrame: null,
              zoom: null,
              scrubbing: null,
              loop: null,
              dirty: false,
            },
      ),
    'sound.placement.list': () => ok({ placements: [PLACEMENT], streamed: false }),
    'element.get': () => ok({ id: 'el_s', name: 'Dialogue', elementType: 'sound' }),
  });
  // What arrives later is refused by the kernel (registered, not implemented).
  h.available = (ref) =>
    ref.commandId === 'sound.play' || ref.commandId === 'sound.import'
      ? { enabled: false, reason: `${ref.commandId} arrives with a later checkpoint` }
      : { enabled: true };
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="soundEditor" />
    </HostProvider>,
  );
  return h;
}

const el = <T extends Element>(id: string, kind: new () => T): T => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof kind)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

describe('the sound element editor panel', () => {
  it('with no editor open, says so and Edit Current Sound opens it on the current element', async () => {
    const h = panel(false);
    const edit = await waitFor(() => {
      const b = el('soundEditor.editCurrent', HTMLButtonElement);
      expect(b.disabled).toBe(false);
      return b;
    });
    expect(el('soundEditor.empty', HTMLElement).textContent).toContain('No sound element is being edited');
    fireEvent.click(edit);
    await waitFor(() => {
      expect(sent(h, 'sound.editor.open')).toEqual([{ elementId: 'el_s' }]);
    });
  });

  it('shows the element and the selected placement; its fields, Streamed and OK send their commands', async () => {
    const h = panel(true);
    await waitFor(() => {
      expect(el('soundEditor.element', HTMLElement).textContent).toBe('Dialogue');
      expect(el('soundEditor.startFrame', HTMLInputElement).value).toBe('1');
    });
    expect(el('soundEditor.stopFrame', HTMLInputElement).value).toBe('8');
    expect(el('soundEditor.volume', HTMLInputElement).value).toBe('-3');
    expect(el('soundEditor.currentFrame', HTMLElement).dataset['ttValue']).toBe('3');
    // Playback waits for the audio engine: the kernel's reason.
    await waitFor(() => {
      const play = el('soundEditor.playSound', HTMLButtonElement);
      expect(play.disabled).toBe(true);
      expect(play.title).toBe('sound.play arrives with a later checkpoint');
    });
    const start = el('soundEditor.startFrame', HTMLInputElement);
    fireEvent.focus(start);
    fireEvent.change(start, { target: { value: '3' } });
    fireEvent.keyDown(start, { key: 'Enter' });
    fireEvent.click(el('soundEditor.streamed', HTMLInputElement));
    fireEvent.click(el('soundEditor.next', HTMLButtonElement));
    fireEvent.click(el('soundEditor.ok', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'sound.placement.move')).toEqual([
        { placementId: 'pl_1', startFrame: 3, onOverlap: 'clamp' },
      ]);
      expect(sent(h, 'sound.element.streamed.set')).toEqual([{ elementId: 'el_s', enabled: true }]);
      expect(sent(h, 'sound.editor.state.set')).toEqual([{ currentFrame: 4 }]);
      expect(sent(h, 'sound.editor.close')).toEqual([{ commit: true }]);
    });
  });

  it('Cancel on a dirty copy asks first; Keep Editing keeps it, Discard drops it', async () => {
    const h = panel(true, true);
    const cancel = await waitFor(() => el('soundEditor.cancel', HTMLButtonElement));
    await waitFor(() => {
      expect(el('soundEditor.element', HTMLElement).textContent).toBe('Dialogue (edited)');
    });
    fireEvent.click(cancel);
    fireEvent.click(el('soundEditor.discard.keep', HTMLButtonElement));
    expect(document.querySelector('[data-tt-id="soundEditor.discard"]')).toBeNull();
    expect(sent(h, 'sound.editor.close')).toEqual([]);
    fireEvent.click(cancel);
    fireEvent.click(el('soundEditor.discard.discard', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'sound.editor.close')).toEqual([{ commit: false }]);
    });
  });
});

// M8 C8.1b (07 §9.2, §9.3): the editor's waveforms. Each placement's mix is read as the working copy has it, again when
// a held edit changes it (no sound.element.changed follows one), always (Waveform Display governs the Timeline and the
// Exposure Sheet only); the selected placement's source is read in seconds at the panel's zoom, with its duration.
describe("the sound element editor's waveforms", () => {
  it('reads the placement and its source with its properties line; a held edit reads the placement again and shows a clip', async () => {
    let volume = -3;
    const h = createScriptedHost({
      'app.state.get': () => ok(STATE),
      'cell.selection.get': () =>
        ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_s', currentFrame: 1 }),
      'sound.editor.state.get': () =>
        ok({
          open: true,
          elementId: 'el_s',
          selectedPlacementId: 'pl_1',
          currentFrame: 3,
          zoom: 50,
          scrubbing: false,
          loop: false,
          dirty: volume !== -3,
        }),
      'sound.placement.list': () =>
        ok({ placements: [{ ...PLACEMENT, assetId: 'as_1', missing: false, volume }], streamed: false }),
      'element.get': () => ok({ id: 'el_s', name: 'Dialogue', elementType: 'sound' }),
      'sound.asset.get': () =>
        ok({
          assetId: 'as_1',
          name: 'line1.wav',
          channels: 2,
          bitDepth: 16,
          sampleRate: 44100,
          durationSec: 2.5,
          missing: false,
        }),
      // The placement's mix passes full scale once its volume is raised (the clip indicator); the asset's does not.
      'sound.waveform.get': (p) =>
        ok({
          fps: 24,
          startFrame: 1,
          endFrame: 1,
          frames: [{ frame: 1, min: -0.5, max: 'placementId' in p && volume > 0 ? 1.25 : 0.9 }],
        }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="soundEditor" />
      </HostProvider>,
    );
    const placementReads = () => sent(h, 'sound.waveform.get').filter((p) => 'placementId' in p);
    await waitFor(() => {
      // 16 pixels a frame at zoom 50: a bucket a pixel column (C81B-R1S-03).
      expect(placementReads()).toEqual([{ placementId: 'pl_1', bucketsPerFrame: 16 }]);
      // 160 pixels a second at zoom 50: a bucket of 2 pixels is 0.0125 s; 2.5 s is 200 of them.
      expect(sent(h, 'sound.waveform.get').filter((p) => 'assetId' in p)).toEqual([
        { assetId: 'as_1', bucketSeconds: 0.0125, startFrame: 1, endFrame: 200 },
      ]);
    });
    expect(sent(h, 'sound.asset.get')).toEqual([{ assetId: 'as_1' }]);
    expect(sent(h, 'sound.settings.get')).toEqual([]);
    // 07 §2.4's properties line in the current-sound header; no clip indicator at -3.
    await waitFor(() => {
      expect(el('soundEditor.currentSound', HTMLElement).textContent).toBe(
        'line1.wav \u2014 Stereo, 16-bit, 44.100 kHz, 2.500 s',
      );
    });
    expect(document.querySelector('[data-tt-id="soundEditor.clip"]')).toBeNull();
    // The editor asked for again with nothing changed: no waveform read.
    act(() => {
      h.event('shell.soundEditor', { open: true, elementId: 'el_s', editorId: 'sound-editor-1' });
    });
    await waitFor(() => {
      expect(sent(h, 'sound.placement.list').length).toBeGreaterThan(1);
    });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(placementReads()).toHaveLength(1);
    // A held volume change: the working copy's waveform is read again.
    volume = 20;
    act(() => {
      h.event('shell.soundEditor', { open: true, elementId: 'el_s', editorId: 'sound-editor-1' });
    });
    await waitFor(() => {
      expect(placementReads()).toHaveLength(2);
    });
    // Its peak after the raised volume passes full scale: the clip indicator shows (07 §9.5).
    await waitFor(() => {
      expect(el('soundEditor.clip', HTMLElement).textContent).toBe('Clip');
    });
  });
});
