// A colour chip: the value over a checker, so a translucent colour shows as one (M7 design note 3 §4.3; 03 §6.2).
import type { Rgba } from './editorModel';
import { colourChipStyle } from './swatchLayout';

/** A chip with its name under it. */
export function ColourChip({ id, name, colour }: { id: string; name: string; colour: Rgba | null }) {
  return (
    <span className="colour-chip-named">
      <span
        className="colour-chip"
        role="img"
        aria-label={`${name} colour`}
        data-tt-role="image"
        data-tt-id={id}
        title={name}
        style={colourChipStyle(colour)}
      />
      <span className="colour-chip-name" aria-hidden="true">
        {name}
      </span>
    </span>
  );
}

/** The previous colour's chip: a button that goes back to it (ruling G-25 item 6). */
export function PreviousChip({
  id,
  colour,
  title,
  disabled,
  onClick,
}: {
  id: string;
  colour: Rgba | null;
  title: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <span className="colour-chip-named">
      <button
        type="button"
        className="colour-chip colour-previous-chip"
        data-tt-role="button"
        data-tt-id={id}
        data-tt-gui-only="typing"
        aria-label="Previous colour"
        title={title}
        disabled={disabled}
        onClick={onClick}
        style={colourChipStyle(colour)}
      />
      <span className="colour-chip-name" aria-hidden="true">
        Previous
      </span>
    </span>
  );
}
