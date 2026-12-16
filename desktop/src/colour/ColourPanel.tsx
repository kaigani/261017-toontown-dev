// The Colour panel (03 §2; M7 design note 3 §3): the palette and style selectors, the swatch commands, the swatch
// list and the panel's context menu. Every control sends a registered command through the one entry point and shows
// the kernel's answer, read again on the kernel's events (an agent's change, an undo, a tint or an import shows here
// too). Every control is disabled, never hidden, when its command is unavailable, with the kernel's reason as its tip.
import { useMemo, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { ContextMenu } from '../shell/ContextMenu';
import { menuAt, type MenuAt } from '../shell/contextMenuModel';
import { optionRef, runChosen } from '../shell/listControl';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useStoreValue } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';
import type { StoreState } from '../state/store';
import type { AppState } from '../state/types';
import { colourMenu, NO_SWATCH } from './colourMenu';
import { chipBackground, styleUseText, type Swatch } from './colourModel';
import { SwatchList } from './SwatchList';
import { useColourPanel } from './useColourPanel';
import { useSwatchUsage } from './useSwatchUsage';

/** Objects are selected in the drawing (03 §2.3: a click on a swatch then recolours them). */
const objectsSelected = (s: StoreState): boolean => {
  const sel = (s.slices.appState as AppState | null | undefined)?.selection;
  return sel?.context === 'drawing' && sel.ids.length > 0;
};

export function ColourPanel() {
  useRenderProbe('ColourPanel');
  const actions = useActions();
  const { palettes, palette, current, sceneStyles, previews } = useColourPanel();
  const selected = useStoreValue(objectsSelected);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const usage = useSwatchUsage();
  const visible = useMemo(() => palettes?.palettes.filter((p) => !p.hidden) ?? [], [palettes]);
  const paletteId = palette?.id ?? null;
  const styleId = (paletteId && sceneStyles?.[paletteId]) ?? current?.styleId ?? null;
  const colourId = current?.paletteId === paletteId ? current.colourId : null;

  const refs = useMemo(() => {
    const p = paletteId ? { paletteId } : {};
    const r = {
      addColour: { commandId: 'colour.swatch.create', params: { ...p, kind: 'solid' } },
      addTexture: { commandId: 'colour.swatch.create', params: { ...p, kind: 'texture' } },
      edit: { commandId: 'colour.editor.open', params: colourId ? { colourId } : {} },
      del: { commandId: 'colour.swatch.delete', params: colourId ? { colourId } : {} },
      names: { commandId: 'colour.swatchNames.set', params: {} },
      palette: { commandId: 'colour.palette.select', params: p },
      style: { commandId: 'colour.style.select', params: { ...p, ...(styleId ? { styleId } : {}) } },
    } satisfies Record<string, CommandRef>;
    return { ...r, list: Object.values(r) };
  }, [paletteId, colourId, styleId]);
  const availability = useAvailability(refs.list);
  const namesShown = availability(refs.names)?.checked !== false;

  /** The parameters a control sends: the kernel's completed ones (a toggle's next state), else its own. */
  const sent = (ref: CommandRef): Record<string, unknown> => {
    const p = availability(ref)?.params;
    return typeof p === 'object' && p !== null ? (p as Record<string, unknown>) : { ...ref.params };
  };
  // Edit Colour and Delete Colour need a selected swatch (03 §2.5; ruling G-37 item 1). With no project the kernel's
  // own reason stands.
  const noSwatch = palette && !colourId ? NO_SWATCH : null;
  const why = (key: 'addColour' | 'addTexture' | 'edit' | 'del' | 'names'): string | null => {
    const a = availability(refs[key]);
    if ((key === 'edit' || key === 'del') && noSwatch) return noSwatch;
    return enabledIn(a) ? null : (a?.reason ?? '');
  };
  const button = (
    key: 'addColour' | 'addTexture' | 'edit' | 'del' | 'names',
    id: string,
    label: string,
    perform = false,
  ) => {
    const ref = refs[key];
    const reason = why(key);
    return (
      <button
        type="button"
        disabled={reason !== null}
        title={reason ? reason : label}
        aria-pressed={key === 'names' ? namesShown : undefined}
        data-tt-role="button"
        data-tt-id={id}
        data-tt-command={ref.commandId}
        data-tt-params={JSON.stringify(sent(ref))}
        onClick={() => {
          // The flows that collect a value first (a texture's file) go through `perform`; the rest run as they are.
          void (perform
            ? actions.perform(ref.commandId, { ...ref.params })
            : actions.run(ref.commandId, sent(ref)));
        }}
      >
        {label}
      </button>
    );
  };

  // The lists say why they are disabled (design note 3 §3.1; ruling G-27 item 4): the kernel's reason, or that there
  // is nothing to list.
  const paletteFacts = availability(refs.palette);
  const styleFacts = availability(refs.style);
  const noList = palettes ? 'The project has no palette shown' : 'No project is open';
  const paletteWhy =
    visible.length === 0 ? noList : enabledIn(paletteFacts) ? null : (paletteFacts?.reason ?? noList);
  const styleWhy =
    !palette || palette.styles.length === 0
      ? noList
      : enabledIn(styleFacts)
        ? null
        : (styleFacts?.reason ?? noList);

  const choose = (s: Swatch) => {
    void actions.run('colour.current.set', { colourId: s.colourId }).then((env) => {
      // Two commands (03 §16.1 item 9): the current colour (not undoable), then the recolour of the selection (one step).
      if (env.status === 'ok' && selected)
        void actions.run('colour.selection.apply', { colourId: s.colourId });
    });
  };

  return (
    <div
      className="colour-panel"
      data-tt-role="panel"
      data-tt-id="colour"
      data-tt-label="Colour"
      onContextMenu={(e) => {
        e.preventDefault();
        setMenu(menuAt(e));
      }}
    >
      {!palettes && <p className="empty">No project is open.</p>}
      <div className="colour-header">
        <select
          aria-label="Palette"
          value={paletteId ?? ''}
          disabled={paletteWhy !== null}
          title={paletteWhy ?? 'Palette'}
          data-tt-role="list"
          data-tt-id="colour.palette"
          data-tt-command="colour.palette.select"
          onChange={runChosen(actions)}
        >
          {visible.map((p) => (
            <option
              key={p.id}
              value={p.id}
              {...optionRef('colour.palette', p.id, p.name, 'colour.palette.select', { paletteId: p.id })}
            >
              {p.name}
            </option>
          ))}
        </select>
        <select
          aria-label="Style"
          value={styleId ?? ''}
          disabled={styleWhy !== null}
          title={styleWhy ?? 'Style of the current scene'}
          data-tt-role="list"
          data-tt-id="colour.style"
          data-tt-command="colour.style.select"
          onChange={runChosen(actions)}
        >
          {(palette?.styles ?? []).map((s) => (
            <option
              key={s.id}
              value={s.id}
              title={styleUseText(s)}
              {...optionRef('colour.style', s.id, s.name, 'colour.style.select', {
                paletteId: palette?.id,
                styleId: s.id,
              })}
            >
              {s.name}
            </option>
          ))}
        </select>
        <button
          type="button"
          className="colour-menu-button"
          aria-label="Colour menu"
          title="Colour menu"
          data-tt-role="button"
          data-tt-id="colour.menuButton"
          data-tt-gui-only="disclose"
          onClick={(e) => {
            setMenu(menuAt(e));
          }}
        >
          ⋯
        </button>
      </div>
      <div className="colour-buttons">
        {button('addColour', 'colour.addColour', 'Add Colour')}
        {button('addTexture', 'colour.addTexture', 'Add Texture…', true)}
        {button('edit', 'colour.editColour', 'Edit Colour…')}
        {button('del', 'colour.deleteColour', 'Delete Colour')}
        {button('names', 'colour.showNames', namesShown ? 'Hide Names' : 'Show Names')}
      </div>
      {palette && (
        <SwatchList
          swatches={palette.swatches}
          currentId={colourId}
          namesShown={namesShown}
          // The values are of the style the kernel resolved for the current scene (design note 3 §3.6).
          background={(s) => chipBackground(s, palette.styleId, previews.get(s.colourId))}
          onHover={usage.hover}
          onChoose={choose}
          onEdit={(s) => {
            void actions.run('colour.editor.open', { colourId: s.colourId });
          }}
          onDelete={() => {
            // The Delete Colour button's call, and nothing when the button is disabled (its tip says why).
            if (why('del') === null) void actions.run('colour.swatch.delete', sent(refs.del));
          }}
          onMove={(s, index) => {
            void actions.run('colour.swatch.move', { colourId: s.colourId, index });
          }}
        />
      )}
      <p className="colour-usage" role="status" data-tt-id="colour.usage">
        {usage.line ?? ''}
      </p>
      {menu && (
        <ContextMenu
          id="colour.contextMenu"
          label="Colour"
          at={menu}
          groups={colourMenu(
            palette,
            styleId,
            colourId,
            (from) => {
              // The dialog's flow: the call without `toColourId` (colourFlows.tsx).
              void actions.perform('colour.recolour.apply', { fromColourId: from });
            },
            noList,
          )}
          onClose={() => {
            setMenu(null);
          }}
        />
      )}
    </div>
  );
}
