// The chooser for colour fields (M7 design note 3 §4.4; 03 §6.1): the editor's colour area, slider, model fields and
// Alpha, without the swatch controls, as a popover of a field's chip. It holds a draft and hands the field one colour:
// at OK, or when it closes by a press outside it, if the draft differs from the field's colour. Cancel and Escape
// hand nothing. It previews nothing in the document: the chip shows the draft. What the colour does is the field's:
// a staged field fills its text (its dialog sends it), a live field sends its own command once.
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';

import { placeChooser } from './chooserPlacement';
import { ColourChip, PreviousChip } from './ColourChip';
import { chooserText, parseHex, type Rgba } from './editorModel';
import { ColourPickers } from './ColourPickers';
import { colourChipStyle } from './swatchLayout';
import { usePopoverEscape } from '../shell/modalFocus';

const BLACK: Rgba = { r: 0, g: 0, b: 0, a: 255 };

export function ColourChooserButton(props: {
  /** The chip's id; the popover's controls are `colourChooser.*`. */
  id: string;
  /** The field's colour (`#RRGGBB` or `#RRGGBBAA`), or anything else for none (the chooser starts from black). */
  value: string;
  /** Whether the field holds alpha (a field without it hands `#RRGGBB` and shows no Alpha). */
  alpha: boolean;
  label: string;
  disabled?: boolean;
  /** The command the field sends with the colour, declared on the chip and OK; none for a staged field. */
  command?: string;
  /** The chip's own look: the field's colour (the default), or a fixed role. */
  role?: string;
  onPick: (text: string) => void;
}) {
  const { id, value, alpha, label, disabled = false, command, onPick } = props;
  const [host, setHost] = useState<Element | null>(null);
  const chip = useRef<HTMLButtonElement | null>(null);
  const current = parseHex(value);
  const shown = current ?? BLACK;
  const declare = command ? { 'data-tt-command': command } : { 'data-tt-gui-only': 'disclose' };
  return (
    <span className="colour-chooser">
      <button
        ref={chip}
        type="button"
        className="colour-chooser-chip"
        role={props.role}
        data-tt-role="button"
        data-tt-id={id}
        {...declare}
        aria-label={`${label}: ${current ? chooserText(current, alpha) : 'none'}`}
        aria-expanded={host !== null}
        aria-haspopup="dialog"
        title={`${label}: ${current ? chooserText(current, alpha) : 'none'}`}
        disabled={disabled}
        style={colourChipStyle(current)}
        onClick={() => {
          const within = chip.current?.closest('[role="dialog"]') ?? document.body;
          setHost((h) => (h ? null : within));
        }}
      />
      {host && (
        <ChooserPopover
          start={shown}
          previous={current}
          alpha={alpha}
          label={label}
          command={command}
          owner={id}
          host={host}
          onClose={(picked) => {
            setHost(null);
            // The focus was in the chooser that goes: back to its chip, inside the dialog around it if there is one.
            if (document.activeElement?.closest('[data-tt-id="colourChooser"]')) chip.current?.focus();
            if (
              picked !== null &&
              (current === null || chooserText(picked, alpha) !== chooserText(current, alpha))
            )
              onPick(chooserText(picked, alpha));
          }}
        />
      )}
    </span>
  );
}

function ChooserPopover(props: {
  start: Rgba;
  previous: Rgba | null;
  alpha: boolean;
  label: string;
  command: string | undefined;
  owner: string;
  /** Where it is drawn: the dialog its field sits in, so it stays inside that modal, or the page. Not beside the field,
   *  whose panel or scrolled area would cut it off. */
  host: Element;
  /** The draft at OK or a close by a press outside; null at Cancel or Escape. */
  onClose: (picked: Rgba | null) => void;
}) {
  const { start, previous, alpha, label, command, owner, host, onClose } = props;
  const [draft, setDraft] = useState<Rgba>(alpha ? start : { ...start, a: 255 });
  const box = useRef<HTMLDivElement | null>(null);
  const latest = useRef({ draft, onClose });
  useEffect(() => {
    latest.current = { draft, onClose };
  });
  // Escape closes the chooser only, not a dialog it sits in (the one modal key path, `modalFocus.ts`).
  usePopoverEscape(() => {
    latest.current.onClose(null);
  });
  useEffect(() => {
    // A press outside the chooser and its chip closes it with the draft.
    const onDown = (e: PointerEvent) => {
      const t = e.target instanceof Node ? e.target : null;
      const chip = document.querySelector(`[data-tt-id="${owner}"]`);
      if (t && (box.current?.contains(t) || chip?.contains(t))) return;
      latest.current.onClose(latest.current.draft);
    };
    window.addEventListener('pointerdown', onDown, true);
    return () => {
      window.removeEventListener('pointerdown', onDown, true);
    };
  }, [owner]);
  // Placed against its chip, inside the window, and again whenever the window or a scrolled area around it moves.
  const [place, setPlace] = useState<CSSProperties>({ left: 0, top: 0, visibility: 'hidden' });
  useLayoutEffect(() => {
    const put = () => {
      const el = box.current;
      const chip = document.querySelector(`[data-tt-id="${owner}"]`)?.getBoundingClientRect();
      if (!el || !chip) return;
      const p = placeChooser(
        chip,
        { width: el.offsetWidth, height: Math.max(el.offsetHeight, el.scrollHeight) },
        { width: window.innerWidth, height: window.innerHeight },
      );
      setPlace({ left: p.left, top: p.top, ...(p.maxHeight === null ? {} : { maxHeight: p.maxHeight }) });
    };
    const moved = (e: Event) => {
      if (!(e.target instanceof Node && box.current?.contains(e.target))) put();
    };
    put();
    window.addEventListener('resize', put);
    window.addEventListener('scroll', moved, true);
    return () => {
      window.removeEventListener('resize', put);
      window.removeEventListener('scroll', moved, true);
    };
  }, [owner]);
  const declare = command ? { 'data-tt-command': command } : { 'data-tt-gui-only': 'typing' };
  return createPortal(
    <div
      ref={box}
      className="colour-chooser-popover"
      style={place}
      role="dialog"
      aria-label={label}
      data-tt-role="dialog"
      data-tt-id="colourChooser"
    >
      <ColourPickers
        idPrefix="colourChooser"
        colour={draft}
        alpha={alpha}
        disabled={false}
        onChange={(c) => {
          setDraft(alpha ? c : { ...c, a: 255 });
        }}
      />
      <div className="colour-editor-chips">
        <ColourChip id="colourChooser.newChip" name="New" colour={draft} />
        <PreviousChip
          id="colourChooser.previousChip"
          title={previous ? 'Previous colour: go back to it' : 'The field had no colour'}
          disabled={previous === null}
          colour={previous}
          onClick={() => {
            if (previous) setDraft(alpha ? previous : { ...previous, a: 255 });
          }}
        />
      </div>
      <div className="dialog-buttons">
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="colourChooser.cancel"
          data-tt-gui-only="dismiss"
          onClick={() => {
            onClose(null);
          }}
        >
          Cancel
        </button>
        <button
          type="button"
          className="button-default"
          data-tt-role="button"
          data-tt-id="colourChooser.ok"
          {...declare}
          onClick={() => {
            onClose(draft);
          }}
        >
          OK
        </button>
      </div>
    </div>,
    host,
  );
}
