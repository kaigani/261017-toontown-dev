// The Motion recording panel (05 §14.1-§14.2; design note 10 §6; M6 C6.2b): the Record tool's options, kept per user
// with the view settings (ruling F-64). Capture speed (the scene's frame rate × this, 0.1-10), smoothness (0-100) and
// the automatic extension of the animated drawings' exposures, read with `anim.record.options.get` and each committed
// as one `anim.record.options.set` (a user setting, not undoable). The panel reads again on the kernel's announcement
// (`anim.display.changed` with `option: "recording"`), so an agent's change shows here too; a refused value returns
// the field to the kernel's value with the reason (E-53).
import { useCallback, useEffect, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import { NumericField } from '../shell/NumericField';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { parseRecordOptions, type RecordOptions } from './recordingModel';

const COMMAND = 'anim.record.options.set';

export function MotionRecordingPanel() {
  useRenderProbe('MotionRecordingPanel');
  const { engine } = useShell();
  const actions = useActions();
  const [options, setOptions] = useState<RecordOptions | null>(null);
  const gate = useReadGate();

  const read = useCallback((): void => {
    const live = gate();
    void engine
      .run('anim.record.options.get', {})
      .done.then((env) => {
        if (live()) setOptions(env.status === 'ok' ? parseRecordOptions(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine, gate]);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    read();
    void engine
      .onEvent((e) => {
        const option = (e.payload as { option?: unknown } | null)?.option;
        if (
          (e.name === 'anim.display.changed' && option === 'recording') ||
          e.name === 'project.opened' ||
          e.name === 'project.closed'
        ) {
          reader.current();
        }
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2): a change between the first read and the subscription is not lost.
        reader.current();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, read]);

  return (
    <div
      className="panel-body motion-recording"
      data-tt-role="panel"
      data-tt-id="motionRecording"
      data-tt-label="Motion recording"
    >
      {options ? (
        <>
          <div className="field">
            <label>
              Capture speed (× the frame rate){' '}
              <NumericField
                id="motionRecording.captureSpeed"
                label="Capture speed"
                value={options.captureSpeed}
                range={{ min: 0.1, max: 10 }}
                step={0.1}
                command={COMMAND}
                params={{ captureSpeed: options.captureSpeed }}
                onCommit={(v) => actions.submitTyped(COMMAND, { captureSpeed: v })}
              />
            </label>
          </div>
          <div className="field">
            <label>
              Smoothness{' '}
              <NumericField
                id="motionRecording.smoothness"
                label="Smoothness"
                value={options.smoothness}
                range={{ min: 0, max: 100 }}
                step={1}
                command={COMMAND}
                params={{ smoothness: options.smoothness }}
                onCommit={(v) => actions.submitTyped(COMMAND, { smoothness: v })}
              />
            </label>
          </div>
          <label className="field">
            <input
              type="checkbox"
              checked={options.autoExtendExposure}
              data-tt-role="checkbox"
              data-tt-id="motionRecording.autoExtend"
              data-tt-command={COMMAND}
              data-tt-params={JSON.stringify({ autoExtendExposure: !options.autoExtendExposure })}
              onChange={() => {
                // The shown state follows the kernel's announcement, not this click.
                void actions.run(COMMAND, { autoExtendExposure: !options.autoExtendExposure });
              }}
            />{' '}
            Extend the animated drawings&apos; exposures over the recorded frames
          </label>
          <p className="hint" data-tt-role="text" data-tt-id="motionRecording.hint">
            Choose the Motion recording tool, then drag the selected element&apos;s box: from inside to record
            its position, a scale handle its scale, the rotation handle its rotation.
          </p>
        </>
      ) : null}
    </div>
  );
}
