// The presets of the current effect's type as buttons, a picture over a name (06 §3.7; M7 C7.2b, design note 5 §5.3).
// A click applies one, a step of its own; the buttons' menu and the grid's hold the rest. The pictures are the kernel's,
// read for the buttons in view only and read again when the kernel says that a preset changed. A particle effect's presets
// stand under a heading for each particle type (M7 C7.3b, design note 7 §6.2), and go to one block.
import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { EngineApi } from '../ipc';
import { useActions } from '../shell/actionsApi';
import { ContextMenu } from '../shell/ContextMenu';
import { menuAt, type MenuAt } from '../shell/contextMenuModel';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { ParticleIcon } from './effectIcons';
import { particleName } from './particleModel';
import {
  parsePresets,
  presetMenu,
  presetsMenu,
  presetsOf,
  type PresetRef,
  type PresetTarget,
} from './presetModel';
import { presetPicturesOf } from './presetPictures';

const PREFIX = 'properties.effect.presets';

function usePicture(engine: EngineApi, id: string) {
  const pictures = presetPicturesOf(engine);
  // Where nothing can tell (a test's document), every button counts as in view.
  const [seen, setSeen] = useState(typeof IntersectionObserver === 'undefined');
  const [url, setUrl] = useState(() => pictures.get(id));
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
  useEffect(() => (seen ? pictures.watch(id, setUrl) : undefined), [pictures, id, seen]);
  return { host, url };
}

function PresetButton(props: {
  preset: PresetRef;
  params: Record<string, unknown>;
  disabled: boolean;
  reason: string | undefined;
  onApply: () => void;
  onMenu: (at: MenuAt) => void;
}) {
  const { engine } = useShell();
  const { preset } = props;
  const { host, url } = usePicture(engine, preset.id);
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

/** The block of a particle effect that its presets go to. */
export interface PresetBlock {
  readonly blockId: string;
  readonly particleType: string;
  /** The types with a heading, in their order. */
  readonly types: readonly string[];
  /** Why nothing can be given to it now, or null. */
  readonly why: string | null;
}

/** Memoised: the page around it follows every played frame, the presets do not (E-84 item 3). */
export const PresetGrid = memo(function PresetGrid({
  effectId,
  type,
  block,
}: {
  effectId: string;
  type: string;
  block?: PresetBlock;
}) {
  useRenderProbe('PresetGrid');
  const { engine } = useShell();
  const actions = useActions();
  const [all, setAll] = useState<readonly PresetRef[] | null>(null);
  const [menu, setMenu] = useState<{ at: MenuAt; preset: PresetRef | null } | null>(null);
  // The presets are the application's, the same in every project.
  const gate = useReadGate('window');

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
        if (e.name === 'fx.preset.changed') read();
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

  const blockId = block?.blockId;
  const target = useMemo<PresetTarget>(
    () => (blockId === undefined ? { effectId } : { effectId, blockId }),
    [effectId, blockId],
  );
  // The headings a person opened or closed, while the block keeps its type: its own is open, the others closed.
  const of = block ? `${block.blockId} ${block.particleType}` : '';
  const [headings, setHeadings] = useState<{ of: string; open: Readonly<Record<string, boolean>> }>({
    of,
    open: {},
  });
  const isOpen = (t: string) =>
    (headings.of === of ? headings.open[t] : undefined) ?? t === block?.particleType;
  const shown = all ? presetsOf(all, type) : [];
  const first = shown[0];
  const create = { commandId: 'fx.preset.create', params: { ...target } };
  const availability = useAvailability([
    create,
    ...(first ? [{ commandId: 'fx.preset.apply', params: { presetId: first.id, ...target } }] : []),
  ]);
  if (!all) return null;
  // One answer for the grid: what refuses one preset of the type (a locked effect) refuses them all.
  const apply = first
    ? availability({ commandId: 'fx.preset.apply', params: { presetId: first.id, ...target } })
    : undefined;
  const save = availability(create);
  const why = block?.why ?? null;
  const button = (p: PresetRef) => {
    const params = { presetId: p.id, ...target };
    const changes =
      block && p.particleType !== null && p.particleType !== block.particleType
        ? `${p.name}: makes the block ${particleName(p.particleType)}`
        : undefined;
    return (
      <PresetButton
        key={p.id}
        preset={p}
        params={params}
        disabled={why !== null || !enabledIn(apply)}
        reason={why ?? apply?.reason ?? changes}
        onApply={() => {
          void actions.perform('fx.preset.apply', params);
        }}
        onMenu={(at) => {
          setMenu({ at, preset: p });
        }}
      />
    );
  };
  return (
    <fieldset className="field-group" data-tt-role="group" data-tt-id={PREFIX}>
      <legend>Presets</legend>
      {block ? (
        // The block's own type first, the others in their order: its ten stand under the type buttons, where the page
        // opens, whichever type it is (06 §3.7, ruling G-64 item 2).
        [
          ...block.types.filter((t) => t === block.particleType),
          ...block.types.filter((t) => t !== block.particleType),
        ].map((t) => (
          <div key={t} className="preset-type">
            <button
              type="button"
              className="preset-heading"
              aria-expanded={isOpen(t)}
              data-tt-role="button"
              data-tt-id={`${PREFIX}.type.${t}`}
              data-tt-gui-only="disclose"
              onClick={() => {
                const open = !isOpen(t);
                setHeadings((h) => ({ of, open: { ...(h.of === of ? h.open : {}), [t]: open } }));
              }}
            >
              <span aria-hidden="true">{isOpen(t) ? '▾' : '▸'}</span>
              <ParticleIcon type={t} /> {particleName(t)}
            </button>
            {isOpen(t) && (
              <div className="preset-grid">{shown.filter((p) => p.particleType === t).map(button)}</div>
            )}
          </div>
        ))
      ) : (
        <div className="preset-grid">{shown.map(button)}</div>
      )}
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
          data-tt-params={JSON.stringify(target)}
          onClick={() => {
            void actions.perform('fx.preset.create', { ...target });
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
          groups={menu.preset ? presetMenu(menu.preset, target) : presetsMenu(all, target)}
          onClose={() => {
            setMenu(null);
          }}
        />
      )}
    </fieldset>
  );
});
