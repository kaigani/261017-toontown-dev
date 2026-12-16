// The Colour panel's context menu (03 §2.2; M7 design note 3 §3.5): every colour, palette and style command, by group,
// the same from a right-click and from the panel's menu button.
import type { MenuGroup } from '../shell/contextMenuModel';
import type { Palette } from './colourModel';

/** Why a control for the selected swatch is disabled without one (03 §2.5; ruling G-37 item 1). */
export const NO_SWATCH = 'no swatch is selected';

/** Why a control for the palette or the style is disabled without one. */
export const NO_PALETTE = 'no palette is shown';

/** Replace Uses with nothing to replace with (the palette holds only the current colour). */
export const NO_OTHER_COLOUR = 'the palette has no other colour to replace it with';

/** The panel's context menu (design note 3 §3.5): every colour, palette and style command, by group. */
export function colourMenu(
  palette: Palette | null,
  styleId: string | null,
  colourId: string | null,
  /** Opens Replace Uses' dialog for `colourId` (the item's reference is the dialog's default call, so the menu does
   *  not perform it). */
  replaceUses?: (colourId: string) => void,
  /** Why there is no palette: none is shown, or no project is open. */
  noPalette: string = NO_PALETTE,
): MenuGroup[] {
  const pid = palette?.id;
  const p = pid ? { paletteId: pid } : {};
  // A command is not offered without the id it needs (ruling G-37 item 1): the kernel would refuse the call, and its
  // availability, asked without one, cannot say so.
  const needsColour = colourId ? {} : { unavailable: palette ? NO_SWATCH : noPalette };
  const needsPalette = pid ? {} : { unavailable: noPalette };
  const needsStyle = pid && styleId ? {} : { unavailable: noPalette };
  // Replace Uses opens its dialog with the first other swatch chosen: the item declares that complete call (the
  // dialog's default), so its availability is the call's own; with no other swatch it cannot be completed.
  const other = colourId ? palette?.swatches.find((s) => s.colourId !== colourId) : undefined;
  return [
    {
      label: 'Colour',
      items: [
        {
          id: 'addColour',
          label: 'Add Colour',
          command: 'colour.swatch.create',
          params: { ...p, kind: 'solid' },
        },
        {
          id: 'addTexture',
          label: 'Add Texture…',
          command: 'colour.swatch.create',
          params: { ...p, kind: 'texture' },
        },
        {
          id: 'editColour',
          label: 'Edit Colour…',
          command: 'colour.editor.open',
          params: colourId ? { colourId } : {},
          ...needsColour,
        },
        {
          id: 'deleteColour',
          label: 'Delete Colour',
          command: 'colour.swatch.delete',
          params: colourId ? { colourId } : {},
          ...needsColour,
        },
        {
          id: 'replaceUses',
          label: 'Replace Uses of This Colour With…',
          command: 'colour.recolour.apply',
          params: colourId
            ? { fromColourId: colourId, ...(other ? { toColourId: other.colourId } : {}) }
            : {},
          ...(colourId && !other ? { unavailable: NO_OTHER_COLOUR } : needsColour),
          ...(colourId && replaceUses
            ? {
                onSelect: () => {
                  replaceUses(colourId);
                },
              }
            : {}),
        },
        {
          id: 'showNames',
          label: 'Show Colour Names',
          command: 'colour.swatchNames.set',
          params: {},
        },
      ],
    },
    {
      label: 'Palette',
      items: [
        { id: 'newPalette', label: 'New Palette…', command: 'colour.palette.create', params: {} },
        {
          id: 'duplicatePalette',
          label: 'Duplicate Palette',
          command: 'colour.palette.duplicate',
          params: p,
          ...needsPalette,
        },
        {
          id: 'renamePalette',
          label: 'Rename Palette…',
          command: 'colour.palette.rename',
          params: p,
          ...needsPalette,
        },
        {
          id: 'deletePalette',
          label: 'Delete Palette…',
          command: 'colour.palette.delete',
          params: p,
          ...needsPalette,
        },
        {
          id: 'importPalette',
          label: 'Import Palette…',
          command: 'colour.palette.import',
          params: {},
        },
        {
          id: 'exportPalette',
          label: 'Export Palette…',
          command: 'colour.palette.export',
          params: {},
          ...needsPalette,
        },
        {
          id: 'autoUpdate',
          label: 'Auto Colour Update',
          command: 'colour.autoColourUpdate.set',
          params: {},
        },
      ],
    },
    {
      label: 'Style',
      items: [
        {
          id: 'duplicateStyle',
          label: 'Duplicate Style',
          command: 'colour.style.duplicate',
          params: { ...p, ...(styleId ? { styleId } : {}) },
          ...needsStyle,
        },
        {
          id: 'renameStyle',
          label: 'Rename Style…',
          command: 'colour.style.rename',
          params: { ...p, ...(styleId ? { styleId } : {}) },
          ...needsStyle,
        },
        {
          id: 'deleteStyle',
          label: 'Delete Style',
          command: 'colour.style.delete',
          params: { ...p, ...(styleId ? { styleId } : {}) },
          ...needsStyle,
        },
        {
          id: 'tintOffset',
          label: 'Tint Offset…',
          command: 'colour.tintDialog.open',
          params: { mode: 'offset' },
        },
        {
          id: 'tintBlend',
          label: 'Tint Blend…',
          command: 'colour.tintDialog.open',
          params: { mode: 'blend' },
        },
      ],
    },
    {
      label: 'Missing colours',
      items: [
        {
          id: 'missing',
          label: 'List Missing Colours',
          command: 'colour.missing.list',
          params: {},
        },
        {
          id: 'recover',
          label: 'Recover Colours',
          command: 'colour.recovery.run',
          params: { all: true },
        },
      ],
    },
  ];
}
