// The views' context menus (M4 C4.4a, reviews/M4-design-panels.md §9; D-40 answers 11 and 12). Each item sends the
// command its main-menu item sends (02 §4.4 line 296; `menu.json`), with the main menu's availability.
import type { MenuGroup } from '../shell/contextMenuModel';

/**
 * The general edit items (01 §6), each naming the selection context the menu was opened for (D-60 item 2,
 * C44A-R1-02; 01 §6.4 keeps a selection per context): the Drawing family acts on the drawing's selection and
 * the scene family on the staging selection, in either view, whichever panel has the focus. The commands'
 * `context` parameter (spec A: `auto|drawing|staging|...`) is the command layer's own way to say so.
 */
function editItems(context: 'drawing' | 'staging'): MenuGroup {
  return {
    items: [
      { id: 'cut', label: 'Cut', command: 'edit.cut', params: { context } },
      { id: 'copy', label: 'Copy', command: 'edit.copy', params: { context } },
      { id: 'paste', label: 'Paste', command: 'edit.paste', params: { context } },
      { id: 'selectAll', label: 'Select All', command: 'edit.selectAll', params: { context } },
      { id: 'deselectAll', label: 'Deselect All', command: 'edit.deselectAll', params: { context } },
    ],
  };
}

/**
 * The Drawing family (02 §4.4 lines 291-296): the Drawing view's menu, and the Camera view's while a drawing tool is
 * active. Feather Edges has no item until its owner implements `draw.feather.apply` (D-40 answer 11).
 */
export const DRAWING_MENU: readonly MenuGroup[] = [
  editItems('drawing'),
  {
    label: 'Arrange',
    items: [
      {
        id: 'arrange.front',
        label: 'Bring to Front',
        command: 'draw.arrange.apply',
        params: { to: 'front' },
      },
      {
        id: 'arrange.forward',
        label: 'Bring Forward',
        command: 'draw.arrange.apply',
        params: { to: 'forward' },
      },
      {
        id: 'arrange.backward',
        label: 'Send Backward',
        command: 'draw.arrange.apply',
        params: { to: 'backward' },
      },
      { id: 'arrange.back', label: 'Send to Back', command: 'draw.arrange.apply', params: { to: 'back' } },
    ],
  },
  {
    label: 'Transform',
    items: [
      {
        id: 'flip.horizontal',
        label: 'Flip Horizontal',
        command: 'draw.flip.apply',
        params: { axis: 'horizontal' },
      },
      {
        id: 'flip.vertical',
        label: 'Flip Vertical',
        command: 'draw.flip.apply',
        params: { axis: 'vertical' },
      },
      { id: 'rotate.90cw', label: 'Rotate 90° CW', command: 'draw.rotate.apply', params: { by: '90cw' } },
      { id: 'rotate.90ccw', label: 'Rotate 90° CCW', command: 'draw.rotate.apply', params: { by: '90ccw' } },
      { id: 'rotate.180', label: 'Rotate 180°', command: 'draw.rotate.apply', params: { by: '180' } },
    ],
  },
  {
    items: [
      { id: 'group', label: 'Group', command: 'draw.group.create' },
      { id: 'ungroup', label: 'Ungroup', command: 'draw.group.delete' },
    ],
  },
  {
    items: [
      { id: 'flatten', label: 'Flatten', command: 'draw.flatten.apply' },
      { id: 'optimize', label: 'Optimize', command: 'draw.optimize.apply' },
      { id: 'smooth', label: 'Smooth', command: 'draw.smooth.apply' },
      { id: 'centreLine', label: 'Extract Centre Line', command: 'draw.centreLine.apply' },
      { id: 'linesToBrush', label: 'Convert Lines to Brush', command: 'draw.linesToBrush.apply' },
    ],
  },
  { items: [{ id: 'breakApart', label: 'Break Text Apart', command: 'draw.breakApart.apply' }] },
];

/** The Fill Mapping items' reason when the tool manipulates nothing (03 §8.7: the tool acts on the object it selected). */
export const NO_FILL_TARGET = 'select a gradient or texture fill with the Edit Texture tool';

/**
 * The Edit Texture tool's items (03 §8.7; M7 design note 3 §6), first in the Drawing family's menu while the tool is
 * active: Copy Fill Mapping copies the manipulated object's mapping (`colour.fillMapping.get {toClipboard: true}`);
 * Paste Fill Mapping applies the copied one to it (`colour.fillMapping.set {mapping: "clipboard"}`). The object is the
 * one this tool selected, as the scene answer names it (`fillMapping`); without one both items are disabled with
 * `NO_FILL_TARGET` and nothing is asked of the kernel.
 */
export function fillMappingItems(
  target: { readonly drawingId: string; readonly objectId: string } | null,
): MenuGroup {
  return {
    label: 'Fill Mapping',
    items: [
      {
        id: 'fillMapping.copy',
        label: 'Copy Fill Mapping',
        command: 'colour.fillMapping.get',
        params: target
          ? { drawingId: target.drawingId, objectId: target.objectId, toClipboard: true }
          : { toClipboard: true },
        ...(target ? {} : { unavailable: NO_FILL_TARGET }),
      },
      {
        id: 'fillMapping.paste',
        label: 'Paste Fill Mapping',
        command: 'colour.fillMapping.set',
        params: target
          ? { drawingId: target.drawingId, objectIds: [target.objectId], mapping: 'clipboard' }
          : { objectIds: [], mapping: 'clipboard' },
        ...(target ? {} : { unavailable: NO_FILL_TARGET }),
      },
    ],
  };
}

/** The display options of 05 §4 in its order, as View › Staging Display has them (`menu.json`): toggles with the
 *  kernel's mark. Effects in Views is `fx.allEffects.set` (05 line 1428), M7's: shown disabled with its owner until
 *  then (SI-226; ruling F-47 item 1, C61B-R1B-02). */
const DISPLAY_ITEMS: readonly [string, string, string][] = [
  ['allPegs', 'Show All Pegs', 'anim.display.allPegs.set'],
  ['pivotPath', 'Pivot Path', 'anim.display.pivotPath.set'],
  ['pegGhosts', 'Peg Ghosts', 'anim.display.pegGhosts.set'],
  ['arms', 'Element Arms', 'anim.display.arms.set'],
  ['frameMarkers', 'Frame Markers', 'anim.display.frameMarkers.set'],
  ['effects', 'Effects in Views', 'fx.allEffects.set'],
  ['envelopes', 'Bone Envelopes', 'anim.display.envelopes.set'],
  ['smoothPaths', 'Smooth Paths', 'anim.display.smoothPaths.set'],
  ['antialiasToolOverlays', 'Smooth Tool Furniture', 'anim.display.antialiasToolOverlays.set'],
];

/**
 * The scene family (the Camera, Top and Side views with a scene tool; D-40 answer 12; M6 C6.1, design note 4 §3.5):
 * 05 §3.2 lines 326-328: the general edit items, stacking order, collapse and expand, the hierarchy navigation,
 * attach to next object and detach from parent, previous and next motion point (M6 C6.2's), lock and unlock all, and
 * show/hide of the display options. Each item sends what its Animation, Element or View menu item sends; the items
 * that act on elements name the scene view's selection (`ids`, the staging selection when the menu opens; M6 C6.1b,
 * found by the D-39 rows: without them the commands' default, the Timeline's selected rows, was locked or moved).
 * Without a selection they leave the target to the command's default.
 */
export function sceneMenu(ids: readonly string[]): readonly MenuGroup[] {
  const els = ids.length > 0 ? { elementIds: [...ids] } : {};
  return [
    editItems('staging'),
    {
      label: 'Arrange',
      items: (
        [
          ['front', 'Bring to Front'],
          ['forward', 'Bring Forward'],
          ['backward', 'Send Backward'],
          ['back', 'Send to Back'],
        ] as const
      ).map(([to, label]) => ({
        id: `order.${to}`,
        label,
        command: 'element.order.move',
        params: { ...els, to, order: 'timeline' },
      })),
    },
    {
      label: 'Hierarchy',
      items: [
        {
          id: 'collapse',
          label: 'Collapse',
          command: 'element.collapsed.set',
          params: { ...els, collapsed: true },
        },
        {
          id: 'expand',
          label: 'Expand',
          command: 'element.collapsed.set',
          params: { ...els, collapsed: false },
        },
        ...(
          [
            ['parent', 'Select Parent'],
            ['children', 'Select Children'],
            ['firstChild', 'Select First Child'],
            ['prevSibling', 'Select Previous Sibling'],
            ['nextSibling', 'Select Next Sibling'],
          ] as const
        ).map(([relation, label]) => ({
          id: `select.${relation}`,
          label,
          command: 'anim.hierarchy.select',
          params: { relation },
        })),
        {
          // 05 §13.1: the skeleton of the bone or skin element (design note 13 §7).
          id: 'select.skeletonRoot',
          label: 'Select Skeleton Root',
          command: 'anim.skeleton.root.select',
          params: ids.length === 1 ? { fromId: ids[0] } : {},
        },
        {
          id: 'attach',
          label: 'Attach to Next Object',
          command: 'anim.hierarchy.attach',
          params: ids.length > 0 ? { childIds: [...ids], parentId: 'next' } : { parentId: 'next' },
        },
        {
          id: 'detach',
          label: 'Detach from Parent',
          command: 'anim.hierarchy.detach',
          params: ids.length > 0 ? { nodeIds: [...ids] } : {},
        },
      ],
    },
    {
      // 05 §9.6: the selected node's previous / next motion point (the kernel's selection; M6 C6.2b, design note 10 §4).
      items: [
        {
          id: 'motionPoint.previous',
          label: 'Previous Motion Point',
          command: 'anim.path.point.select',
          params: ids.length === 1 ? { nodeId: ids[0], relation: 'prev' } : { relation: 'prev' },
        },
        {
          id: 'motionPoint.next',
          label: 'Next Motion Point',
          command: 'anim.path.point.select',
          params: ids.length === 1 ? { nodeId: ids[0], relation: 'next' } : { relation: 'next' },
        },
      ],
    },
    {
      // 05 §12.2: Add camera, not current (M6 C6.2b, design note 10 §5).
      items: [{ id: 'addCamera', label: 'Add Camera', command: 'anim.camera.create', params: {} }],
    },
    {
      items: [
        { id: 'lock', label: 'Lock', command: 'element.lock.set', params: { ...els, locked: true } },
        {
          id: 'unlockAll',
          label: 'Unlock All',
          command: 'element.lock.set',
          params: { locked: false, apply: 'all' },
        },
      ],
    },
    {
      label: 'Display',
      items: DISPLAY_ITEMS.map(([option, label, command]) => ({
        id: `display.${option}`,
        label,
        command,
        params: {},
        check: true,
      })),
    },
  ];
}

/** The scene family's menu without a selection (the commands' default targets). */
export const SCENE_MENU: readonly MenuGroup[] = sceneMenu([]);
