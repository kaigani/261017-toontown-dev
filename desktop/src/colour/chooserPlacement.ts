// Where the colour chooser opens (M7 design note 3 §4.4; ruling G-28 item 4(d)): under its chip, above it when there is
// no room under, beside neither when there is room for neither, and always inside the window. A chooser taller than the
// window scrolls inside it. Its width never passes `chooserRoom` (`styles.css`, `.colour-chooser-popover`; ruling G-34
// item 5): a floating panel may be 160 wide.

export interface ChipBox {
  readonly left: number;
  readonly top: number;
  readonly bottom: number;
}

export interface ChooserPlace {
  readonly left: number;
  readonly top: number;
  /** Set when the chooser is taller than the window: it scrolls within this height. */
  readonly maxHeight: number | null;
}

/** The gap to the chip, and to the window's edges. */
const GAP = 4;

/** The most of one side of the window the chooser takes. */
export const chooserRoom = (side: number) => Math.max(0, side - 2 * GAP);

const within = (at: number, length: number, area: number) => Math.max(GAP, Math.min(at, area - GAP - length));

export function placeChooser(
  chip: ChipBox,
  size: { readonly width: number; readonly height: number },
  area: { readonly width: number; readonly height: number },
): ChooserPlace {
  const left = within(chip.left, size.width, area.width);
  const room = chooserRoom(area.height);
  if (size.height > room) return { left, top: GAP, maxHeight: room };
  const under = chip.bottom + GAP;
  if (under + size.height <= area.height - GAP) return { left, top: Math.max(GAP, under), maxHeight: null };
  const above = chip.top - GAP - size.height;
  if (above >= GAP) return { left, top: within(above, size.height, area.height), maxHeight: null };
  return { left, top: within(under, size.height, area.height), maxHeight: null };
}
