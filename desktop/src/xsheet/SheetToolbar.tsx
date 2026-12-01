// The Exposure Sheet's toolbar (04 §12.2; reviews/M5-design-xsheet-view.md section 1): quick-add of the five cell-based
// element types, the thumbnails toggle, the static light-table panel and element list toggles, and the scene selector.
// Each item is a command reference whose enabled state comes from the kernel's availability (ruling O-10); a toggle
// sends its next state, read from the view state the sheet follows (`shell.xsheetView`). The scene selector's commands
// (`storyline.*`, 08) belong to M9 C9.2: it shows the current scene, disabled with that owner, until then.
import { useMemo } from 'react';

import type { CommandRef } from '../shell/availability';
import { useActions } from '../shell/actionsApi';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import type { XsheetView } from './model';
import { useRenderProbe } from '../state/renderProbe';

/** The quick-add types (04 §12.2) with their labels. */
const ADD: readonly (readonly [string, string])[] = [
  ['drawing', 'Add Drawing Element'],
  ['image', 'Add Image Element'],
  ['sound', 'Add Sound Element'],
  ['media', 'Add Media Element'],
  ['annotation', 'Add Annotation Element'],
];

/** The scene selector's owner (08's scene list and current scene: `storyline.scene.list`, `storyline.currentScene.set`). */
export const SCENE_SELECTOR_OWNER = 'M9 C9.2';

interface Item {
  readonly id: string;
  readonly label: string;
  readonly ref: CommandRef;
  readonly pressed?: boolean;
}

export function SheetToolbar(props: { readonly view: XsheetView | null; readonly sceneName: string | null }) {
  useRenderProbe('SheetToolbar');
  const actions = useActions();
  const { view } = props;
  const items = useMemo<readonly Item[]>(() => {
    const add = ADD.map(([type, label]) => ({
      id: `add.${type}`,
      label,
      ref: { commandId: 'element.create', params: { type } },
    }));
    const thumbnails = view?.thumbnails ?? false;
    const lightTable = view?.lightTable ?? false;
    const elementList = view?.elementList ?? false;
    return [
      ...add,
      {
        id: 'thumbnails',
        label: 'Thumbnails',
        ref: { commandId: 'xsheet.display.set', params: { thumbnails: !thumbnails } },
        pressed: thumbnails,
      },
      {
        id: 'lightTablePanel',
        label: 'Static Light Table',
        ref: { commandId: 'xsheet.panel.set', params: { lightTable: !lightTable } },
        pressed: lightTable,
      },
      {
        id: 'elementList',
        label: 'Element List',
        ref: { commandId: 'xsheet.panel.set', params: { elementList: !elementList } },
        pressed: elementList,
      },
    ];
  }, [view]);
  const refs = useMemo(() => items.map((i) => i.ref), [items]);
  const availability = useAvailability(refs);
  return (
    <div
      className="xsheet-toolbar"
      role="toolbar"
      aria-label="Exposure Sheet toolbar"
      data-tt-role="toolbar"
      data-tt-id="xsheet.toolbar"
    >
      {items.map((item) => {
        const facts = availability(item.ref);
        const enabled = enabledIn(facts);
        const why = facts?.reason;
        return (
          <button
            key={item.id}
            type="button"
            disabled={!enabled}
            aria-label={item.label}
            {...(item.pressed !== undefined ? { 'aria-pressed': item.pressed } : {})}
            title={!enabled && why ? `${item.label} — ${why}` : item.label}
            data-tt-role="button"
            data-tt-id={`xsheet.${item.id}`}
            data-tt-label={item.label}
            data-tt-command={item.ref.commandId}
            data-tt-params={JSON.stringify(item.ref.params)}
            onClick={() => {
              void actions.perform(item.ref.commandId, item.ref.params);
            }}
          >
            {item.label}
          </button>
        );
      })}
      <select
        disabled
        aria-label="Scene"
        title={`Scene — arrives with ${SCENE_SELECTOR_OWNER}`}
        data-tt-role="field"
        data-tt-id="xsheet.scene"
        data-tt-gui-only="placeholder"
        value={props.sceneName ?? ''}
        onChange={() => undefined}
      >
        <option value={props.sceneName ?? ''}>{props.sceneName ?? 'No scene'}</option>
      </select>
    </div>
  );
}
