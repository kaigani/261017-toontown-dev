// The keyframe buttons of an effect's page (06 §2.10; M7 C7.2b, design note reviews/M7-design-effects-window.md §5.1; C7.3b for
// the particles'): the steps to the keyframes beside the frame, the one that makes or takes the frame's, and the line
// that says beforehand what a change of a value does.
import { useActions } from '../shell/actionsApi';

const PREFIX = 'properties.effect';

export function KeyframeRow(props: {
  frame: number;
  /** The keyframes beside the frame. */
  before: number | null;
  after: number | null;
  isKeyframe: boolean;
  disabled: boolean;
  reason: string | undefined;
  command: 'fx.keyframe.add' | 'fx.keyframe.remove';
  params: Record<string, unknown>;
  /** What a change of a value does here. */
  text: string;
}) {
  const actions = useActions();
  const { frame, isKeyframe, command, params } = props;
  const step = (id: string, label: string, text: string, to: number | null) => (
    <button
      type="button"
      disabled={to === null}
      title={to === null ? `${label}: there is none.` : `${label}: frame ${String(to)}`}
      aria-label={label}
      data-tt-role="button"
      data-tt-id={`${PREFIX}.${id}`}
      data-tt-command="timeline.currentFrame.set"
      data-tt-params={JSON.stringify({ frame: to ?? frame })}
      onClick={() => {
        if (to !== null) void actions.perform('timeline.currentFrame.set', { frame: to });
      }}
    >
      {text}
    </button>
  );
  return (
    <div className="effect-keys" data-tt-role="group" data-tt-id={`${PREFIX}.keys`}>
      {step('key.previous', 'Previous keyframe', '‹', props.before)}
      <button
        type="button"
        aria-pressed={isKeyframe}
        disabled={props.disabled}
        {...(props.reason ? { title: props.reason } : {})}
        data-tt-role="button"
        data-tt-id={`${PREFIX}.key`}
        data-tt-command={command}
        data-tt-params={JSON.stringify(params)}
        onClick={() => {
          void actions.perform(command, params);
        }}
      >
        {isKeyframe ? 'Remove Keyframe' : 'Add Keyframe'}
      </button>
      {step('key.next', 'Next keyframe', '›', props.after)}
      <small data-tt-role="text" data-tt-id={`${PREFIX}.keyMode`}>
        {props.text}
      </small>
    </div>
  );
}
