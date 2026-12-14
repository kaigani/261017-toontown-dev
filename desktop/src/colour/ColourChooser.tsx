// The chooser for colour fields (M7 design note 3 §4.4; 03 §6.1): the editor's colour area, slider, model fields and
// Alpha, without the swatch controls, as a popover of a field's chip. It holds a draft and hands the field one colour:
// at OK, or when it closes by a press outside it, if the draft differs from the field's colour. Cancel and Escape
// hand nothing. It previews nothing in the document: the chip shows the draft. What the colour does is the field's:
// a staged field fills its text (its dialog sends it), a live field sends its own command once.
import { useEffect, useRef, useState } from 'react';

import { chooserText, css, parseHex, type Rgba } from './editorModel';
import { ColourPickers } from './ColourPickers';
import { chipStyle } from './swatchLayout';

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
  const [open, setOpen] = useState(false);
  const current = parseHex(value);
  const shown = current ?? BLACK;
  const declare = command ? { 'data-tt-command': command } : { 'data-tt-gui-only': 'disclose' };
  return (
    <span className="colour-chooser">
      <button
        type="button"
        className="colour-chooser-chip"
        role={props.role}
        data-tt-role="button"
        data-tt-id={id}
        {...declare}
        aria-label={`${label}: ${current ? chooserText(current, alpha) : 'none'}`}
        aria-expanded={open}
        aria-haspopup="dialog"
        title={`${label}: ${current ? chooserText(current, alpha) : 'none'}`}
        disabled={disabled}
        style={chipStyle(current ? `linear-gradient(${css(current)}, ${css(current)})` : 'transparent')}
        onClick={() => {
          setOpen((o) => !o);
        }}
      />
      {open && (
        <ChooserPopover
          start={shown}
          previous={current}
          alpha={alpha}
          label={label}
          command={command}
          owner={id}
          onClose={(picked) => {
            setOpen(false);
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
  /** The draft at OK or a close by a press outside; null at Cancel or Escape. */
  onClose: (picked: Rgba | null) => void;
}) {
  const { start, previous, alpha, label, command, owner, onClose } = props;
  const [draft, setDraft] = useState<Rgba>(alpha ? start : { ...start, a: 255 });
  const box = useRef<HTMLDivElement | null>(null);
  const latest = useRef({ draft, onClose });
  useEffect(() => {
    latest.current = { draft, onClose };
  });
  useEffect(() => {
    // Escape closes the chooser only (caught before a dialog's own Escape); a press outside the chooser and its chip
    // closes it with the draft.
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopImmediatePropagation();
      latest.current.onClose(null);
    };
    const onDown = (e: PointerEvent) => {
      const t = e.target instanceof Node ? e.target : null;
      const chip = document.querySelector(`[data-tt-id="${owner}"]`);
      if (t && (box.current?.contains(t) || chip?.contains(t))) return;
      latest.current.onClose(latest.current.draft);
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('pointerdown', onDown, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('pointerdown', onDown, true);
    };
  }, [owner]);
  const declare = command ? { 'data-tt-command': command } : { 'data-tt-gui-only': 'typing' };
  return (
    <div
      ref={box}
      className="colour-chooser-popover"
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
        <span
          data-tt-role="image"
          data-tt-id="colourChooser.newChip"
          title="New"
          style={chipStyle(`linear-gradient(${css(draft)}, ${css(draft)})`)}
        />
        <span
          data-tt-role="image"
          data-tt-id="colourChooser.previousChip"
          title="Previous"
          style={chipStyle(previous ? `linear-gradient(${css(previous)}, ${css(previous)})` : 'transparent')}
        />
      </div>
      <div className="dialog-buttons">
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="colourChooser.ok"
          {...declare}
          onClick={() => {
            onClose(draft);
          }}
        >
          OK
        </button>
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
      </div>
    </div>
  );
}
