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
          id: 'colour.menu.addColour',
          label: 'Add Colour',
          command: 'colour.swatch.create',
          params: { ...p, kind: 'solid' },
        },
        {
          id: 'colour.menu.addTexture',
          label: 'Add Texture…',
          command: 'colour.swatch.create',
          params: { ...p, kind: 'texture' },
        },
        {
          id: 'colour.menu.editColour',
          label: 'Edit Colour…',
          command: 'colour.editor.open',
          params: colourId ? { colourId } : {},
        },
        {
          id: 'colour.menu.deleteColour',
          label: 'Delete Colour',
          command: 'colour.swatch.delete',
          params: colourId ? { colourId } : {},
        },
        {
          id: 'colour.menu.replaceUses',
          label: 'Replace Uses of This Colour With…',
          command: 'colour.recolour.apply',
          params: colourId ? { fromColourId: colourId } : {},
        },
        {
          id: 'colour.menu.showNames',
          label: 'Show Colour Names',
          command: 'colour.swatchNames.set',
          params: {},
        },
      ],
    },
    {
      label: 'Palette',
      items: [
        { id: 'colour.menu.newPalette', label: 'New Palette…', command: 'colour.palette.create', params: {} },
        {
          id: 'colour.menu.duplicatePalette',
          label: 'Duplicate Palette',
          command: 'colour.palette.duplicate',
          params: p,
        },
        {
          id: 'colour.menu.renamePalette',
          label: 'Rename Palette…',
          command: 'colour.palette.rename',
          params: p,
        },
        {
          id: 'colour.menu.deletePalette',
          label: 'Delete Palette…',
          command: 'colour.palette.delete',
          params: p,
        },
        {
          id: 'colour.menu.importPalette',
          label: 'Import Palette…',
          command: 'colour.palette.import',
          params: {},
        },
        {
          id: 'colour.menu.exportPalette',
          label: 'Export Palette…',
          command: 'colour.palette.export',
          params: {},
        },
        {
          id: 'colour.menu.autoUpdate',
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
          id: 'colour.menu.duplicateStyle',
          label: 'Duplicate Style',
          command: 'colour.style.duplicate',
          params: { ...p, ...(styleId ? { styleId } : {}) },
        },
        {
          id: 'colour.menu.renameStyle',
          label: 'Rename Style…',
          command: 'colour.style.rename',
          params: { ...p, ...(styleId ? { styleId } : {}) },
        },
        {
          id: 'colour.menu.deleteStyle',
          label: 'Delete Style',
          command: 'colour.style.delete',
          params: { ...p, ...(styleId ? { styleId } : {}) },
        },
        {
          id: 'colour.menu.tintOffset',
          label: 'Tint Offset…',
          command: 'colour.tintDialog.open',
          params: { mode: 'offset' },
        },
        {
          id: 'colour.menu.tintBlend',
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
          id: 'colour.menu.missing',
          label: 'List Missing Colours',
          command: 'colour.missing.list',
          params: {},
        },
        {
          id: 'colour.menu.recover',
          label: 'Recover Colours',
          command: 'colour.recovery.run',
          params: { all: true },
        },
      ],
    },
  ];
}
