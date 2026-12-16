// The Effect tools palette (06 §2.5; M7 C7.2b, design note 5 §3): a button for each effect type, which makes one at the
// kernel's default place and shows its page, then the switch of all effects in the views and the parameter rows of the
// current effect. Commands, not tools: nothing stays pressed but the two switches.
import { useEffect, useMemo, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell, useStoreValue } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';
import { appMode, currentElementId, currentElementType } from '../state/selectors';
import { SEEN_IN_STAGING } from './effectFlows';
import { EffectIcon } from './effectIcons';
import { isEffect } from './effectRow';
import { EFFECT_TOOLS } from './effectTools';

const NO_EFFECT = 'Select an effect first.';

/** The types' names as the kernel gives them (`fx.types.list`): facts of the program, read once. */
function useTypeNames(): Readonly<Record<string, string>> {
  const { engine } = useShell();
  const [names, setNames] = useState<Readonly<Record<string, string>>>({});
  useEffect(() => {
    let live = true;
    void engine
      .run('fx.types.list', {})
      .done.then((env) => {
        const types = (env.result as { types?: unknown } | undefined)?.types;
        if (!live || env.status !== 'ok' || !Array.isArray(types)) return;
        const found: Record<string, string> = {};
        for (const t of types as { type?: unknown; displayName?: unknown }[])
          if (typeof t.type === 'string' && typeof t.displayName === 'string') found[t.type] = t.displayName;
        setNames(found);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [engine]);
  return names;
}

export function EffectToolButtons() {
  // The playback render rule (E-84 item 3): nothing here shows the frame.
  useRenderProbe('EffectToolButtons');
  const actions = useActions();
  const names = useTypeNames();
  const drawing = useStoreValue(appMode) === 'drawing';
  const elementId = useStoreValue(currentElementId);
  const elementType = useStoreValue(currentElementType);
  const effect =
    elementType !== null && (isEffect(elementType) || elementType === 'skeleton') ? elementId : null;
  const refs = useMemo<readonly CommandRef[]>(
    () => [
      ...EFFECT_TOOLS.filter((t) => !t.owner).map((t) => ({
        commandId: 'fx.create',
        params: { type: t.type },
      })),
      { commandId: 'fx.allEffects.set', params: {} },
      ...(effect ? [{ commandId: 'timeline.effectParameterRows.set', params: { elementId: effect } }] : []),
    ],
    [effect],
  );
  const availability = useAvailability(refs);
  const all = availability({ commandId: 'fx.allEffects.set', params: {} });
  const rowsParams = { elementId: effect ?? '' };
  const rows = effect
    ? availability({ commandId: 'timeline.effectParameterRows.set', params: rowsParams })
    : undefined;
  const completed = (facts: typeof all, own: Record<string, unknown>) =>
    facts && facts.params !== null && typeof facts.params === 'object'
      ? (facts.params as Record<string, unknown>)
      : own;
  return (
    <>
      {EFFECT_TOOLS.map((t) => {
        const ref = { commandId: 'fx.create', params: { type: t.type } };
        const facts = t.owner ? undefined : availability(ref);
        const label = (t.owner ? undefined : names[t.type]) ?? t.label;
        const why = t.owner ? `${label} arrives with ${t.owner}` : facts?.reason;
        // The kernel's warning (`fx.notVisibleInDrawingMode`), said beforehand.
        const tip = drawing ? `${label}: seen in ${SEEN_IN_STAGING}` : label;
        return (
          <button
            key={t.type}
            type="button"
            className="tool-button effect-tool"
            disabled={t.owner !== undefined || !enabledIn(facts)}
            title={why ?? tip}
            data-tt-role="button"
            data-tt-id={`effectTools.${t.type}`}
            {...(t.owner
              ? { 'data-tt-gui-only': 'placeholder', 'data-tt-owner': t.owner }
              : { 'data-tt-command': 'fx.create', 'data-tt-params': JSON.stringify(ref.params) })}
            onClick={() => {
              if (!t.owner) void actions.perform('fx.create', ref.params);
            }}
          >
            <EffectIcon type={t.type} /> {label}
          </button>
        );
      })}
      <button
        type="button"
        className="tool-button"
        disabled={!enabledIn(all)}
        aria-pressed={all?.checked === true}
        title={all?.reason ?? 'Show the effects in the Camera, Top and Side views'}
        data-tt-role="button"
        data-tt-id="effectTools.allEffects"
        data-tt-command="fx.allEffects.set"
        data-tt-params={JSON.stringify(completed(all, {}))}
        onClick={() => {
          void actions.run('fx.allEffects.set', completed(all, {}));
        }}
      >
        Effects in Views
      </button>
      <button
        type="button"
        className="tool-button"
        disabled={!effect || !enabledIn(rows)}
        aria-pressed={rows?.checked === true}
        title={
          effect ? (rows?.reason ?? 'Show the parameter rows of this effect in the Timeline') : NO_EFFECT
        }
        data-tt-role="button"
        data-tt-id="effectTools.parameterRows"
        data-tt-command="timeline.effectParameterRows.set"
        data-tt-params={JSON.stringify(completed(rows, rowsParams))}
        onClick={() => {
          if (effect) void actions.run('timeline.effectParameterRows.set', completed(rows, rowsParams));
        }}
      >
        Parameter Rows
      </button>
    </>
  );
}
