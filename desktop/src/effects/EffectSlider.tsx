// The slider of an effect's page (M7 C7.2b, design note reviews/M7-design-effects-window.md §5; C7.3b for the particles'): it
// previews while it moves and commits once at its release.
import { useRef, useState } from 'react';

import { tidy } from './effectModel';

/** A slider's own value: what the page showed when the move began, and whether its commit is on the way. */
interface Slid {
  readonly from: number;
  readonly frame: number;
  readonly v: number;
  /** The kernel's value when the commit went: another one is its answer. */
  readonly sent: { readonly at: number } | null;
}

/** A slider that previews while it moves and hands its value once at the release. Its press goes to the kernel, which
 *  refuses the release when the effect is no longer as the press found it (ruling G-46 item 1; E-23): the slider shows
 *  what the person holds and judges nothing itself. */
export function EffectSlider(props: {
  id: string;
  label: string;
  value: number;
  frame: number;
  range: { readonly min: number; readonly max: number };
  step: number;
  /** A value the slider does not stop at: it goes on to the next step. */
  skips?: number;
  disabled: boolean;
  reason: string | undefined;
  command: string;
  params: Record<string, unknown>;
  onPress: () => void;
  onMove: (v: number) => void;
  onDrop: () => void;
  /** Its answer is null when the command was taken. */
  onCommit: (v: number) => Promise<string | null>;
}) {
  const { id, label, value, frame, range, step, disabled } = props;
  const [slid, setSlid] = useState<Slid | null>(null);
  // Escape ends the drag although the button is still down: the moves that follow, and what the browser sends at the
  // release, are not a new one, until the next press or key (ruling G-64 item 1: the value past the slider's end came
  // back as a new move once Escape was let go, and the release committed it).
  const ended = useRef(false);
  // A press was told for this drag: the pointer's, or the first key that moves it.
  const pressed = useRef(false);
  const held = slid !== null && slid.frame === frame ? slid.v : null;
  // The sent value has arrived (or another one, or another frame): the slider shows the kernel's again. Kept, it would
  // come back with an undo to the value it started from.
  if (slid?.sent && (slid.sent.at !== value || slid.frame !== frame)) setSlid(null);
  const drop = () => {
    pressed.current = false;
    setSlid(null);
    props.onDrop();
  };
  const release = () => {
    // The focus loss after a release sends nothing again.
    if (slid === null || slid.sent) {
      pressed.current = false;
      return;
    }
    if (slid.v === value && slid.v === slid.from) {
      drop();
      return;
    }
    pressed.current = false;
    // The thumb keeps the value until the kernel's is here, or the refusal.
    const own = { ...slid, sent: { at: value } };
    setSlid(own);
    void props.onCommit(slid.v).then((refusal) => {
      if (refusal !== null) setSlid((s) => (s === own ? null : s));
    });
  };
  return (
    <input
      type="range"
      min={range.min}
      max={range.max}
      step={step}
      value={Math.max(range.min, Math.min(range.max, held ?? value))}
      aria-label={`${label}: slider`}
      disabled={disabled}
      {...(props.reason ? { title: props.reason, 'data-tt-disabled-reason': props.reason } : {})}
      data-tt-role="slider"
      data-tt-id={`${id}.slider`}
      data-tt-command={props.command}
      data-tt-params={JSON.stringify(props.params)}
      onPointerDown={() => {
        ended.current = false;
        pressed.current = true;
        props.onPress();
      }}
      onChange={(e) => {
        if (ended.current) return;
        const was = held ?? value;
        let v = Number(e.currentTarget.value);
        if (v === props.skips) v = tidy(was > v ? v - step : v + step);
        if (!pressed.current) {
          pressed.current = true;
          props.onPress();
        }
        // A new move before the last one's value came back starts from that value.
        setSlid((s) => ({ from: s === null ? value : s.sent ? s.v : s.from, frame, v, sent: null }));
        props.onMove(v);
      }}
      onKeyDown={(e) => {
        if (e.key !== 'Escape') ended.current = false;
        if (e.key !== 'Escape' || slid === null || slid.sent) return;
        e.preventDefault();
        e.stopPropagation();
        ended.current = true;
        drop();
      }}
      onPointerUp={release}
      onPointerCancel={() => {
        ended.current = false;
        drop();
      }}
      onKeyUp={(e) => {
        // A key let go while the pointer holds the thumb still ends nothing that has not begun.
        if (e.key !== 'Escape' && slid !== null) release();
      }}
      onBlur={release}
    />
  );
}
