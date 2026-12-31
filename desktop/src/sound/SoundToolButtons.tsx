// The Sound tools palette (01 §5.2; 07 lines 156, 369, 623; M8 C8.1b, design note 7): Import Sound, Edit Sound and the
// Lip-sync panel, which 07 reaches "from the sound toolbar", then the two per-user sound switches (07 §8). Commands, not
// tools: nothing stays pressed but the switches.
import { useMemo } from 'react';

import { useActions } from '../shell/actionsApi';
import type { Availability, CommandRef } from '../shell/availability';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useStoreValue } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';
import { currentElementId, currentElementType, sceneId } from '../state/selectors';

/** The parameters as the kernel completes them (a switch's next state, O-10), else the window's own. */
function completed(
  facts: Availability | undefined,
  own: Readonly<Record<string, unknown>>,
): Readonly<Record<string, unknown>> {
  return facts && facts.params !== null && typeof facts.params === 'object'
    ? (facts.params as Record<string, unknown>)
    : own;
}

export function SoundToolButtons() {
  // The playback render rule (E-84 item 3): nothing here shows the frame.
  useRenderProbe('SoundToolButtons');
  const actions = useActions();
  const elementId = useStoreValue(currentElementId);
  const scene = useStoreValue(sceneId);
  // 07 §3, §4.1: Import Sound as a new element; the scene named makes the kernel create one, not fill the current
  // sound element.
  const importParams = useMemo<Record<string, unknown>>(() => (scene ? { sceneId: scene } : {}), [scene]);
  const sound = useStoreValue(currentElementType) === 'sound' ? elementId : null;
  const editParams = useMemo<Record<string, unknown>>(() => (elementId ? { elementId } : {}), [elementId]);
  const lipSyncParams = useMemo<Record<string, unknown>>(
    () => (sound ? { soundElementId: sound } : {}),
    [sound],
  );
  const refs = useMemo<readonly CommandRef[]>(
    () => [
      { commandId: 'sound.import', params: importParams },
      { commandId: 'sound.editor.open', params: editParams },
      { commandId: 'lipsync.panel.open', params: lipSyncParams },
      { commandId: 'sound.playback.set', params: {} },
      { commandId: 'sound.scrubbing.set', params: {} },
    ],
    [importParams, editParams, lipSyncParams],
  );
  const availability = useAvailability(refs);
  const button = (
    id: string,
    label: string,
    title: string,
    ref: CommandRef,
    run: (params: Readonly<Record<string, unknown>>) => void,
    toggle = false,
  ) => {
    const facts = availability(ref);
    const params = toggle ? completed(facts, ref.params) : ref.params;
    return (
      <button
        type="button"
        className="tool-button"
        disabled={!enabledIn(facts)}
        aria-pressed={toggle ? facts?.checked === true : undefined}
        title={facts?.reason ?? title}
        data-tt-role="button"
        data-tt-id={`soundTools.${id}`}
        data-tt-command={ref.commandId}
        data-tt-params={JSON.stringify(params)}
        onClick={() => {
          run(params);
        }}
      >
        {label}
      </button>
    );
  };
  const [importRef, editRef, lipSyncRef, playbackRef, scrubbingRef] = refs as [
    CommandRef,
    CommandRef,
    CommandRef,
    CommandRef,
    CommandRef,
  ];
  return (
    <>
      {button('import', 'Import Sound…', 'Import a sound file as a new sound element', importRef, (p) => {
        void actions.perform('sound.import', p);
      })}
      {button('edit', 'Edit Sound', 'Open the sound element editor on the current element', editRef, (p) => {
        void actions.perform('sound.editor.open', p);
      })}
      {button('lipSync', 'Lip-sync', 'Open the lip-sync panel', lipSyncRef, (p) => {
        void actions.perform('lipsync.panel.open', p);
      })}
      {button(
        'playback',
        'Sound Playback',
        'Play sound during playback',
        playbackRef,
        (p) => {
          void actions.run('sound.playback.set', p);
        },
        true,
      )}
      {button(
        'scrubbing',
        'Sound Scrubbing',
        'Play sound while scrubbing the Timeline',
        scrubbingRef,
        (p) => {
          void actions.run('sound.scrubbing.set', p);
        },
        true,
      )}
    </>
  );
}
