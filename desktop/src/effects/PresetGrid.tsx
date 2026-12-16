// The presets of the current effect's type as buttons, a picture over a name (06 §3.7; M7 C7.2b, design note 5 §5.3).
// A click applies one, a step of its own; the buttons' menu and the grid's hold the rest. The pictures are the kernel's,
// read for the buttons in view only and read again when the kernel says that a preset changed.
import { memo, useCallback, useEffect, useRef, useState } from 'react';

import type { EngineApi } from '../ipc';
import { useActions } from '../shell/actionsApi';
import { ContextMenu } from '../shell/ContextMenu';
import { menuAt, type MenuAt } from '../shell/contextMenuModel';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { parsePresets, presetMenu, presetsMenu, presetsOf, type PresetRef } from './presetModel';

const PREFIX = 'properties.effect.presets';

/** The pictures read so far, by preset and by how often the kernel has said that it changed. They are the kernel's own
 *  renders of a fixed sample, the same in every project. */
const pictures = new Map<string, string>();
const MAX_PICTURES = 200;

function usePicture(engine: EngineApi, id: string, version: number) {
  const key = `${id} ${String(version)}`;
  // Where nothing can tell (a test's document), every button counts as in view.
  const [seen, setSeen] = useState(typeof IntersectionObserver === 'undefined');
  const [read, setRead] = useState<{ key: string; url: string } | null>(null);
  const host = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const e = host.current;
    if (!e || seen) return;
    const o = new IntersectionObserver((entries) => {
      if (entries.some((x) => x.isIntersecting)) setSeen(true);
    });
    o.observe(e);
    return () => {
      o.disconnect();
    };
  }, [seen]);
  useEffect(() => {
    if (!seen || pictures.has(key)) return;
    let live = true;
    void engine
      .run('fx.preset.get', { presetId: id, includeThumbnail: true })
      .done.then((env) => {
        const png = (env.result as { thumbnail?: unknown } | undefined)?.thumbnail;
        if (env.status !== 'ok' || typeof png !== 'string') return;
        const url = `data:image/png;base64,${png}`;
        const oldest = pictures.keys().next().value;
        if (pictures.size >= MAX_PICTURES && oldest !== undefined) pictures.delete(oldest);
        pictures.set(key, url);
        if (live) setRead({ key, url });
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [engine, id, key, seen]);
  return { host, url: read?.key === key ? read.url : pictures.get(key) };
}

function PresetButton(props: {
  preset: PresetRef;
  version: number;
  params: Record<string, unknown>;
  disabled: boolean;
  reason: string | undefined;
  onApply: () => void;
  onMenu: (at: MenuAt) => void;
}) {
  const { engine } = useShell();
  const { preset } = props;
  const { host, url } = usePicture(engine, preset.id, props.version);
  return (
    <button
      ref={host}
      type="button"
      className="preset-button"
      disabled={props.disabled}
      title={props.reason ?? preset.name}
      data-tt-role="button"
      data-tt-id={`${PREFIX}.${preset.id}`}
      data-tt-command="fx.preset.apply"
      data-tt-params={JSON.stringify(props.params)}
      onClick={props.onApply}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        props.onMenu(menuAt(e));
      }}
    >
      {url ? <img src={url} alt="" width={64} height={48} /> : <span className="preset-blank" />}
      <span className="preset-name">{preset.name}</span>
    </button>
  );
}

/** Memoised: the page around it follows every played frame, the presets do not (E-84 item 3). */
export const PresetGrid = memo(function PresetGrid({ effectId, type }: { effectId: string; type: string }) {
  useRenderProbe('PresetGrid');
  const { engine } = useShell();
  const actions = useActions();
  const [all, setAll] = useState<readonly PresetRef[] | null>(null);
  const [versions, setVersions] = useState<Readonly<Record<string, number>>>({});
  const [menu, setMenu] = useState<{ at: MenuAt; preset: PresetRef | null } | null>(null);
  const gate = useReadGate();

  const read = useCallback(() => {
    const live = gate();
    void engine
      .run('fx.preset.list', {})
      .done.then((env) => {
        if (live() && env.status === 'ok') setAll(parsePresets(env.result));
      })
      .catch(() => undefined);
  }, [engine, gate]);
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    read();
    void engine
      .onEvent((e) => {
        if (e.name !== 'fx.preset.changed') return;
        const id = (e.payload as { presetId?: unknown } | undefined)?.presetId;
        if (typeof id === 'string') setVersions((v) => ({ ...v, [id]: (v[id] ?? 0) + 1 }));
        read();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2).
        read();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, read]);

  const shown = all ? presetsOf(all, type) : [];
  const first = shown[0];
  const create = { commandId: 'fx.preset.create', params: { effectId } };
  const availability = useAvailability([
    create,
    ...(first ? [{ commandId: 'fx.preset.apply', params: { presetId: first.id, effectId } }] : []),
  ]);
  if (!all) return null;
  // One answer for the grid: what refuses one preset of the type (a locked effect) refuses them all.
  const apply = first
    ? availability({ commandId: 'fx.preset.apply', params: { presetId: first.id, effectId } })
    : undefined;
  const save = availability(create);
  return (
    <fieldset className="field-group" data-tt-role="group" data-tt-id={PREFIX}>
      <legend>Presets</legend>
      <div className="preset-grid">
        {shown.map((p) => (
          <PresetButton
            key={p.id}
            preset={p}
            version={versions[p.id] ?? 0}
            params={{ presetId: p.id, effectId }}
            disabled={!enabledIn(apply)}
            reason={apply?.reason}
            onApply={() => {
              void actions.perform('fx.preset.apply', { presetId: p.id, effectId });
            }}
            onMenu={(at) => {
              setMenu({ at, preset: p });
            }}
          />
        ))}
      </div>
      {shown.length === 0 && (
        <p className="field-hint" data-tt-role="text" data-tt-id={`${PREFIX}.none`}>
          No presets for this effect type yet.
        </p>
      )}
      <div className="buttons-inline">
        <button
          type="button"
          disabled={!enabledIn(save)}
          {...(save?.reason ? { title: save.reason } : {})}
          data-tt-role="button"
          data-tt-id={`${PREFIX}.save`}
          data-tt-command="fx.preset.create"
          data-tt-params={JSON.stringify({ effectId })}
          onClick={() => {
            void actions.perform('fx.preset.create', { effectId });
          }}
        >
          Save as Preset…
        </button>
        <button
          type="button"
          aria-label="Presets menu"
          aria-haspopup="menu"
          data-tt-role="button"
          data-tt-id={`${PREFIX}.menu`}
          data-tt-gui-only="navigate"
          onClick={(e) => {
            setMenu({ at: menuAt(e), preset: null });
          }}
        >
          ⋯
        </button>
      </div>
      {menu && (
        <ContextMenu
          id={`${PREFIX}.contextMenu`}
          label={menu.preset ? 'Preset' : 'Presets'}
          at={menu.at}
          groups={menu.preset ? presetMenu(menu.preset, effectId) : presetsMenu(all, effectId)}
          onClose={() => {
            setMenu(null);
          }}
        />
      )}
    </fieldset>
  );
});
