// The static light table panel's read model and contexts (04 §15.3, §15.4): `xsheet.lightTable.list`'s items checked,
// and the item and empty-panel menus as data for the shared ContextMenu (item commands on the item's context; panel
// commands on both).
import type { MenuGroup } from '../shell/contextMenuModel';

export interface LightItem {
  readonly itemId: string;
  readonly elementId: string;
  readonly drawingId: string;
  readonly label: string;
  readonly visible: boolean;
  readonly placement: 'over' | 'under';
}

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

export function parseLightTable(v: unknown): LightItem[] {
  const items = obj(v)['items'];
  if (!Array.isArray(items)) return [];
  return items.map(obj).flatMap((i) => {
    const s = (k: string) => (typeof i[k] === 'string' ? i[k] : null);
    const itemId = s('itemId');
    if (itemId === null) return [];
    return [
      {
        itemId,
        elementId: s('elementId') ?? '',
        drawingId: s('drawingId') ?? '',
        label: s('label') ?? itemId,
        visible: i['visible'] !== false,
        placement: i['placement'] === 'over' ? ('over' as const) : ('under' as const),
      },
    ];
  });
}

/** The panel commands (15.4): show all, hide all, overlay all, underlay all, delete all. */
export function lightTablePanelMenu(): MenuGroup[] {
  return [
    {
      items: [
        {
          id: 'xsheet.lightTable.showAll',
          label: 'Show All',
          command: 'xsheet.lightTable.set',
          params: { apply: 'all', visible: true },
        },
        {
          id: 'xsheet.lightTable.hideAll',
          label: 'Hide All',
          command: 'xsheet.lightTable.set',
          params: { apply: 'all', visible: false },
        },
        {
          id: 'xsheet.lightTable.overlayAll',
          label: 'Overlay All',
          command: 'xsheet.lightTable.set',
          params: { apply: 'all', placement: 'over' },
        },
        {
          id: 'xsheet.lightTable.underlayAll',
          label: 'Underlay All',
          command: 'xsheet.lightTable.set',
          params: { apply: 'all', placement: 'under' },
        },
        {
          id: 'xsheet.lightTable.deleteAll',
          label: 'Delete All',
          command: 'xsheet.lightTable.remove',
          params: { all: true },
        },
      ],
    },
  ];
}

/** An item's context: its commands (show / hide, hide all others, delete), then the panel's. */
export function lightTableItemMenu(it: LightItem): MenuGroup[] {
  const ids = { itemIds: [it.itemId] };
  return [
    {
      items: [
        {
          id: 'xsheet.lightTable.item.showHide',
          label: it.visible ? 'Hide' : 'Show',
          command: 'xsheet.lightTable.set',
          params: { ...ids, visible: !it.visible },
        },
        {
          id: 'xsheet.lightTable.item.hideOthers',
          label: 'Hide All Others',
          command: 'xsheet.lightTable.set',
          params: { ...ids, apply: 'others', visible: false },
        },
        {
          id: 'xsheet.lightTable.item.delete',
          label: 'Delete',
          command: 'xsheet.lightTable.remove',
          params: ids,
        },
      ],
    },
    ...lightTablePanelMenu(),
  ];
}
