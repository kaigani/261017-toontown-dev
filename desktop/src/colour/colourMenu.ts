// The Colour panel's context menu (03 §2.2; M7 design note 3 §3.5): every colour, palette and style command, by group,
// the same from a right-click and from the panel's menu button.
import type { MenuGroup } from '../shell/contextMenuModel';
import type { Palette } from './colourModel';

/** The panel's context menu (design note 3 §3.5): every colour, palette and style command, by group. */
export function colourMenu(
  palette: Palette | null,
  styleId: string | null,
  colourId: string | null,
): MenuGroup[] {
  const pid = palette?.id;
  const p = pid ? { paletteId: pid } : {};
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
        },
        {
          id: 'deleteColour',
          label: 'Delete Colour',
          command: 'colour.swatch.delete',
          params: colourId ? { colourId } : {},
        },
        {
          id: 'replaceUses',
          label: 'Replace Uses of This Colour With…',
          command: 'colour.recolour.apply',
          params: colourId ? { fromColourId: colourId } : {},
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
        },
        {
          id: 'renamePalette',
          label: 'Rename Palette…',
          command: 'colour.palette.rename',
          params: p,
        },
        {
          id: 'deletePalette',
          label: 'Delete Palette…',
          command: 'colour.palette.delete',
          params: p,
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
        },
        {
          id: 'renameStyle',
          label: 'Rename Style…',
          command: 'colour.style.rename',
          params: { ...p, ...(styleId ? { styleId } : {}) },
        },
        {
          id: 'deleteStyle',
          label: 'Delete Style',
          command: 'colour.style.delete',
          params: { ...p, ...(styleId ? { styleId } : {}) },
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
