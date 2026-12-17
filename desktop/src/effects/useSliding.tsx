// The one held value of an effect's page (M7 C7.2b, design note reviews/M7-design-effects-window.md §5): what a slider's moves
// send to the kernel before the release, the release itself, and the commands that take their turn after it.
import { useEffect, useRef, useState } from 'react';

import { refusalOf, type FxPreview } from '../ipc/engine';
import { useActions } from '../shell/actionsApi';
import { useShell } from '../state/context';
import { HeldEffect } from './heldEffect';

/** The held value of one effect's page at a frame. `live`: whether a held value shows anywhere (the effect draws nothing
 *  outside its frames). A value held is dropped with the page or the effect. */
export function useSliding(effectId: string, frame: number, live: boolean) {
  const { engine } = useShell();
  const actions = useActions();
  // Why the last slide came to nothing, under its row: a panel in a window of its own has no status line.
  const [slideProblem, setSlideProblem] = useState<{ param: string; text: string } | null>(null);
  const held = useRef<HeldEffect | null>(null);
  const tell = useRef(actions);
  useEffect(() => {
    tell.current = actions;
  }, [actions]);
  useEffect(() => {
    const own = new HeldEffect(
      (v) => engine.fxPreview?.(v) ?? Promise.resolve(null),
      (e) => {
        tell.current.refused(refusalOf(e), 'fx.params.set');
      },
    );
    held.current = own;
    return () => {
      own.drop();
      held.current = null;
    };
  }, [engine, effectId]);

  /** A value typed or picked: the command in its turn after what a slider has sent. */
  const commit = (command: string, p: Record<string, unknown>): Promise<string | null> => {
    const send = () => actions.submitTyped(command, p);
    return held.current?.own(send) ?? send();
  };
  /** What a slider does: `param` names it on the page, `hold` is its value before the release, `command` its commit. */
  const sliding = (
    param: string,
    command: string,
    hold: (v: number) => FxPreview,
    sent: (v: number) => Record<string, unknown>,
  ) => ({
    command,
    onPress: () => {
      setSlideProblem(null);
      held.current?.press(effectId, frame);
    },
    onMove: (v: number) => {
      if (live) held.current?.hold(hold(v));
    },
    onDrop: () => {
      held.current?.drop();
    },
    onCommit: async (v: number) => {
      const refusal =
        (await held.current?.release((effectPress) =>
          actions.submitTyped(command, sent(v), { effectPress }),
        )) ?? null;
      if (refusal !== null) setSlideProblem({ param, text: refusal });
      return refusal;
    },
  });
  const problem = (param: string, id: string) =>
    slideProblem?.param === param && (
      <small className="field-problem" role="alert" data-tt-role="text" data-tt-id={`${id}.slider.problem`}>
        {slideProblem.text}
      </small>
    );
  return { commit, sliding, problem };
}
