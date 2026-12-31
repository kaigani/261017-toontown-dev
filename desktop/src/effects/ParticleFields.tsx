// A particle effect's page in Properties (06 §2.11, §3.8; M7 C7.3b, design note reviews/M7-design-particles-window.md §6): the
// block under the current frame, its type, its presets, its keyframes and every value of it. All of it is one read of
// the kernel (`effect_page`), which steps no simulation; the number of particles comes after it where nobody has counted
// them yet. The sliders preview and commit as the other effects' do: `fx.params.set` for the values with keyframes,
// `fx.block.set` for the block's settings. Nothing is read for a played frame (E-84 item 3).
import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { optionRef, runChosen } from '../shell/listControl';
import { NumericField } from '../shell/NumericField';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate, useReadQueue } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { usePlaying } from '../state/usePlaying';
import { ParticleIcon } from './effectIcons';
import { tidy } from './effectModel';
import { EffectSlider } from './EffectSlider';
import { effectTypeOf } from './effectTools';
import { KeyframeRow } from './KeyframeRow';
import {
  BACKGROUNDS,
  fieldRange,
  lifetimeText,
  MOTION_ROWS,
  NO_CURVE,
  PARTICLE_ROWS,
  parseLifetime,
  parseParticlePage,
  parseParticleTypes,
  parseSpriteSets,
  particleKeyText,
  particleName,
  REGION_ROWS,
  TIME_ROWS,
  whyFixed,
  type ParticlePage,
  type ParticleRow,
  type ParticleTypeFacts,
  type SpriteSetRef,
} from './particleModel';
import { PresetGrid } from './PresetGrid';
import { useSliding } from './useSliding';

const PREFIX = 'properties.effect';
const VALUES = 'fx.params.set';
const SETTINGS = 'fx.block.set';
const SEEDS = { min: 0, max: 4294967295, integer: true };
/** Events after which the page is read again. */
const REREAD = new Set([
  'fx.changed',
  'anim.changed',
  'doc.changed',
  'element.state.changed',
  'project.opened',
  'project.closed',
]);
/** How long the page is at rest before it asks for the particles' number, which can need a simulation. */
const COUNT_AFTER_MS = 300;

/** The facts of the program that the page needs: the particle types and the sprite sets. Read once. */
function useFacts(
  type: string,
): { types: readonly ParticleTypeFacts[]; sets: readonly SpriteSetRef[] } | null {
  const { engine } = useShell();
  const [facts, setFacts] = useState<{
    of: string;
    types: readonly ParticleTypeFacts[];
    sets: readonly SpriteSetRef[];
  } | null>(null);
  const gate = useReadGate('window');
  useEffect(() => {
    const live = gate();
    void Promise.all([
      engine.run('fx.types.get', { effectType: effectTypeOf(type) }).done,
      engine.run('fx.spriteSet.list', {}).done,
    ])
      .then(([types, sets]) => {
        if (live() && types.status === 'ok' && sets.status === 'ok')
          setFacts({ of: type, types: parseParticleTypes(types.result), sets: parseSpriteSets(sets.result) });
      })
      .catch(() => undefined);
  }, [engine, gate, type]);
  return facts?.of === type ? facts : null;
}

/** The particles at the page's frame: the page's own number, else the kernel's once the page has been at rest. */
function useLiveCount(page: ParticlePage, playing: boolean): number | null {
  const { engine } = useShell();
  const [counted, setCounted] = useState<{ page: ParticlePage; n: number } | null>(null);
  useEffect(() => {
    if (playing || page.liveCount !== null) return;
    let token: string | null = null;
    let over = false;
    const timer = setTimeout(() => {
      const asked = engine.run(
        'fx.params.get',
        { effectId: page.effectId, blockId: page.blockId, frame: page.asked },
        { cancellable: true },
      );
      token = asked.token;
      void asked.done
        .then((env) => {
          token = null;
          const n = (env.result as { derived?: { liveCount?: unknown } } | undefined)?.derived?.liveCount;
          if (!over && typeof n === 'number') setCounted({ page, n });
        })
        .catch(() => undefined);
    }, COUNT_AFTER_MS);
    return () => {
      over = true;
      clearTimeout(timer);
      // A long simulation of a frame that nobody looks at any more is not waited for.
      if (token !== null) void engine.cancel(token).catch(() => undefined);
    };
  }, [engine, page, playing]);
  return page.liveCount ?? (counted?.page === page ? counted.n : null);
}

export function ParticleFields({ effectId, type, frame }: { effectId: string; type: string; frame: number }) {
  useRenderProbe('ParticleFields');
  const { engine } = useShell();
  const playing = usePlaying(engine);
  const facts = useFacts(type);
  const [page, setPage] = useState<ParticlePage | null>(null);
  const gate = useReadGate();
  const queue = useReadQueue();
  const read = useCallback(() => {
    if (playing !== false) return;
    // One at a time, the newest frame last: a scrub asks for every frame it passes (F-82 item 3).
    queue(() => {
      const live = gate();
      return (engine.effectPage?.({ effectId, frame }) ?? Promise.resolve(null)).then(
        (v) => {
          if (live()) setPage(parseParticlePage(v));
        },
        () => {
          if (live()) setPage(null);
        },
      );
    });
  }, [engine, gate, queue, effectId, frame, playing]);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    read();
  }, [read]);
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        // Another project may have an effect of this id: nothing of the old one's is shown (ruling G-51 item 2).
        if (e.name === 'project.opened' || e.name === 'project.closed') setPage(null);
        if (REREAD.has(e.name)) reader.current();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2).
        reader.current();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);
  if (!facts || page?.effectId !== effectId) return null;
  return (
    <ParticleBlockPage
      page={page}
      types={facts.types}
      sets={facts.sets}
      type={type}
      playing={playing !== false}
    />
  );
}

/** The page of what was read last: memoised, for the frame that goes by while the playback runs changes nothing here. */
const ParticleBlockPage = memo(function ParticleBlockPage(props: {
  page: ParticlePage;
  types: readonly ParticleTypeFacts[];
  sets: readonly SpriteSetRef[];
  /** The effect's element type. */
  type: string;
  playing: boolean;
}) {
  useRenderProbe('ParticleBlockPage');
  const { page, types, sets } = props;
  const { effectId, blockId } = page;
  const actions = useActions();
  const { commit, sliding, problem } = useSliding(effectId, page.asked, page.inside);
  const count = useLiveCount(page, props.playing);

  // Inside the effect a block is split at the frame; from outside one goes on after the last (06 §3.8.2).
  const adds = page.inside
    ? { label: 'Split Block Here', params: { effectId, frame: page.asked } }
    : { label: 'Add Block', params: { effectId, frame: page.last + 1 } };
  const addAt = adds.params.frame;
  const keyCommand = page.isKeyframe ? 'fx.keyframe.remove' : 'fx.keyframe.add';
  const refs = useMemo<readonly CommandRef[]>(
    () => [
      { commandId: 'fx.block.add', params: { effectId, frame: addAt } },
      { commandId: 'fx.block.remove', params: { blockId } },
      { commandId: 'fx.block.defaults.apply', params: { blockId } },
      { commandId: 'fx.block.seed.set', params: { blockId } },
      { commandId: 'fx.block.type.set', params: { blockId } },
      { commandId: SETTINGS, params: { blockId } },
      { commandId: VALUES, params: { effectId } },
      { commandId: keyCommand, params: { effectId, frame: page.frame } },
    ],
    [effectId, blockId, addAt, keyCommand, page.frame],
  );
  const availability = useAvailability(refs);
  const can = (commandId: string) => {
    const ref = refs.find((r) => r.commandId === commandId);
    return ref ? availability(ref) : undefined;
  };
  const fixed = whyFixed(page);
  const outside = page.known ? fixed : page.inside ? null : whyFixed({ ...page, known: true });
  /** What stands against a command here: `own` is the page's reason, over the kernel's. */
  const against = (commandId: string, own: string | null = fixed) => {
    const facts = can(commandId);
    return { off: own !== null || !enabledIn(facts), why: own ?? facts?.reason };
  };
  const titled = (why: string | undefined) => (why ? { title: why } : {});

  const own = types.find((t) => t.type === page.type);
  const ranges = (own ?? types[0])?.ranges ?? {};

  const button = (
    id: string,
    label: string,
    command: string,
    params: Record<string, unknown>,
    off: boolean,
    why: string | undefined,
    more: { text?: string; pressed?: boolean; icon?: ReactNode } = {},
  ) => (
    <button
      type="button"
      disabled={off}
      {...titled(why)}
      {...(more.text === undefined ? {} : { 'aria-label': label })}
      {...(more.pressed === undefined ? {} : { 'aria-pressed': more.pressed })}
      data-tt-role="button"
      data-tt-id={`${PREFIX}.${id}`}
      data-tt-command={command}
      data-tt-params={JSON.stringify(params)}
      onClick={() => {
        void actions.perform(command, params);
      }}
    >
      {more.icon}
      {more.text ?? label}
    </button>
  );

  const number = (row: ParticleRow, command: typeof VALUES | typeof SETTINGS) => {
    const value = page.values[row.param];
    const declared = ranges[row.param];
    if (typeof value !== 'number' || !declared) return null;
    const id = `${PREFIX}.${row.param}`;
    const range = fieldRange(page, row.param, declared);
    const still =
      row.param === 'bounciness' && page.known && !page.bounces
        ? `${particleName(page.type)} does not bounce.`
        : null;
    const { off, why } = against(command, fixed ?? still);
    const params = (v: number) =>
      command === VALUES
        ? { effectId, frame: page.frame, values: { [row.param]: v } }
        : { blockId, values: { [row.param]: v } };
    const most = row.sliderMax ?? (row.param === 'maxParticles' ? own?.cap : range.max) ?? 0;
    return (
      <div key={row.param} className={row.field ? 'effect-row no-slider' : 'effect-row'}>
        <span className="effect-label">{row.label}</span>
        {!row.field && (
          <EffectSlider
            id={id}
            label={row.label}
            value={value}
            frame={page.asked}
            range={{ min: range.min ?? 0, max: most }}
            step={row.step}
            disabled={off}
            reason={why}
            params={params(value)}
            {...sliding(
              row.param,
              command,
              (v) =>
                command === VALUES
                  ? { effectId, frame: page.asked, values: { [row.param]: v } }
                  : { effectId, frame: page.asked, settings: { blockId, values: { [row.param]: v } } },
              params,
            )}
          />
        )}
        <NumericField
          id={id}
          label={row.label}
          role="field"
          value={value}
          format={row.param === 'lifetimeFrames' ? lifetimeText : (v) => String(tidy(v))}
          {...(row.param === 'lifetimeFrames' ? { parse: parseLifetime } : {})}
          range={range}
          step={row.step}
          command={command}
          params={params(value)}
          disabled={off}
          {...(off && why ? { disabledReason: why, showsDisabled: page.known } : {})}
          onCommit={(v) => commit(command, params(v))}
        />
        {command === VALUES && (
          <button
            type="button"
            className="function-editor"
            disabled
            title={NO_CURVE}
            aria-label={`${row.label}: function editor`}
            data-tt-role="button"
            data-tt-id={`${id}.function`}
            data-tt-command="anim.functionEditor.open"
            data-tt-params={JSON.stringify({ nodeId: effectId, channel: row.param })}
          >
            f(x)
          </button>
        )}
        {problem(row.param, id)}
      </div>
    );
  };

  const group = (id: string, name: string, children: ReactNode) => (
    <fieldset className="field-group" data-tt-role="group" data-tt-id={`${PREFIX}.${id}`}>
      <legend>{name}</legend>
      {children}
    </fieldset>
  );
  const choice = (
    id: string,
    label: string,
    value: string,
    options: readonly (readonly [string, string])[],
    command: string,
    params: (v: string) => Record<string, unknown>,
    off: boolean,
    why: string | undefined,
  ) => (
    <label className="field">
      <span className="field-label">{label}</span>{' '}
      <select
        aria-label={label}
        value={value}
        disabled={off}
        {...titled(why)}
        data-tt-role="field"
        data-tt-id={`${PREFIX}.${id}`}
        data-tt-command={command}
        onChange={runChosen(actions)}
      >
        {options.map(([v, text]) => (
          <option key={v} value={v} {...optionRef(`${PREFIX}.${id}`, v, text, command, params(v))}>
            {text}
          </option>
        ))}
      </select>
    </label>
  );

  const settings = against(SETTINGS);
  const typing = against('fx.block.type.set', outside);
  const add = against('fx.block.add', null);
  const remove = against('fx.block.remove', null);
  const seed = against('fx.block.seed.set');
  const defaults = against('fx.block.defaults.apply');
  const key = against(keyCommand);
  const steps = (id: string, label: string, text: string, to: number | null) =>
    button(
      id,
      label,
      'timeline.currentFrame.set',
      { frame: to ?? page.asked },
      to === null,
      to === null ? `${label}: there is none.` : `${label}: frame ${String(to)}`,
      { text },
    );
  // The set the block has, or the type's own, which stands first in its list.
  const fit = sets.filter((s) => s.particleTypes.includes(page.type));
  const setId = page.spriteSetId ?? own?.spriteSets[0] ?? '';
  const drawn =
    page.drawings > 0 ? `The drawings on the Sprites row are used: ${String(page.drawings)}` : null;
  const set = against(SETTINGS, fixed ?? drawn);
  const typeIds = useMemo(() => types.map((t) => t.type), [types]);
  const grid = useMemo(
    () => ({ blockId, particleType: page.type, types: typeIds, why: outside }),
    [blockId, page.type, typeIds, outside],
  );
  const fade = page.values['fade'] === true;
  const background = page.values['background'];

  return (
    <div className="effect-page" data-tt-role="group" data-tt-id={PREFIX} data-tt-label="Effect">
      {group(
        'block',
        'Block',
        <>
          <p className="block-place" data-tt-role="text" data-tt-id={`${PREFIX}.block.place`}>
            {!page.known && <ParticleIcon type={page.type} />}
            {`Block ${String(page.index + 1)} of ${String(page.count)}, frames ${String(page.blockFirst)} to ${String(page.blockLast)}`}
          </p>
          <div className="buttons-inline">
            {steps('block.previous', 'Previous block', '‹', page.previousBlock)}
            {steps('block.next', 'Next block', '›', page.nextBlock)}
            {button('block.add', adds.label, 'fx.block.add', adds.params, add.off, add.why)}
            {button('block.remove', 'Remove Block', 'fx.block.remove', { blockId }, remove.off, remove.why)}
          </div>
          {fixed !== null && (
            <p className="field-hint" data-tt-role="text" data-tt-id={`${PREFIX}.note`}>
              {page.known
                ? fixed
                : `Unknown type: ${page.type}. It draws nothing; choose a type to use this block.`}
            </p>
          )}
        </>,
      )}
      {group(
        'type',
        'Type',
        <>
          <div className="particle-types">
            {types.map((t) => {
              const here = t.type === page.type;
              return (
                <button
                  key={t.type}
                  type="button"
                  className="tool-button"
                  disabled={typing.off || here}
                  title={
                    typing.why ?? (here ? `The block is ${particleName(t.type)}.` : particleName(t.type))
                  }
                  aria-pressed={here}
                  data-tt-role="button"
                  data-tt-id={`${PREFIX}.type.${t.type}`}
                  data-tt-command="fx.block.type.set"
                  data-tt-params={JSON.stringify({ blockId, type: t.type })}
                  onClick={() => {
                    void actions.perform('fx.block.type.set', { blockId, type: t.type });
                  }}
                >
                  <ParticleIcon type={t.type} /> {particleName(t.type)}
                </button>
              );
            })}
          </div>
          {own &&
            own.variants.length > 0 &&
            choice(
              'variant',
              'Variant',
              page.variant ?? own.variants[0] ?? '',
              own.variants.map((v) => [v, particleName(v)] as const),
              'fx.block.type.set',
              (variant) => ({ blockId, type: page.type, variant }),
              typing.off,
              typing.why,
            )}
        </>,
      )}
      <PresetGrid effectId={effectId} type={effectTypeOf(props.type)} block={grid} />
      <KeyframeRow
        frame={page.asked}
        before={page.previousKey}
        after={page.nextKey}
        isKeyframe={page.isKeyframe}
        disabled={key.off}
        reason={key.why}
        command={keyCommand}
        params={{ effectId, frame: page.frame }}
        text={particleKeyText(page)}
      />
      {group(
        'motion',
        'Motion',
        MOTION_ROWS.map((r) => number(r, VALUES)),
      )}
      {group(
        'particles',
        'Particles',
        <>
          {PARTICLE_ROWS.map((r) => number(r, SETTINGS))}
          <label className="field check-field">
            <input
              type="checkbox"
              checked={fade}
              disabled={settings.off}
              {...titled(settings.why)}
              data-tt-role="checkbox"
              data-tt-id={`${PREFIX}.fade`}
              data-tt-command={SETTINGS}
              data-tt-params={JSON.stringify({ blockId, values: { fade: !fade } })}
              onChange={() => {
                void actions.perform(SETTINGS, { blockId, values: { fade: !fade } });
              }}
            />{' '}
            Fade
          </label>
          {choice(
            'spriteSetId',
            'Sprite set',
            setId,
            fit.map((s) => [s.id, s.name] as const),
            SETTINGS,
            (id) => ({ blockId, values: { spriteSetId: id } }),
            set.off,
            set.why,
          )}
          <p className="field-hint" data-tt-role="text" data-tt-id={`${PREFIX}.liveCount`}>
            {count === null ? 'Counting the particles at this frame' : `${String(count)} at this frame`}
          </p>
        </>,
      )}
      {group(
        'region',
        'Region (particle units)',
        REGION_ROWS.map((r) => number(r, SETTINGS)),
      )}
      {group(
        'time',
        'Time',
        TIME_ROWS.map((r) => number(r, SETTINGS)),
      )}
      {choice(
        'background',
        'Background',
        typeof background === 'string' ? background : '',
        BACKGROUNDS,
        SETTINGS,
        (v) => ({ blockId, values: { background: v } }),
        settings.off,
        settings.why,
      )}
      <div className="field">
        <span className="field-label">Seed</span>{' '}
        <NumericField
          id={`${PREFIX}.seed`}
          label="Seed"
          role="field"
          value={page.seed}
          range={SEEDS}
          step={1}
          command="fx.block.seed.set"
          params={{ blockId, seed: page.seed }}
          disabled={seed.off}
          {...(seed.off && seed.why ? { disabledReason: seed.why, showsDisabled: true } : {})}
          onCommit={(v) => commit('fx.block.seed.set', { blockId, seed: v })}
        />{' '}
        {button('seed.new', 'New Seed', 'fx.block.seed.set', { blockId }, seed.off, seed.why)}
      </div>
      <div className="buttons-inline">
        {button(
          'reset',
          'Reset to Defaults',
          'fx.block.defaults.apply',
          { blockId },
          defaults.off,
          defaults.why,
        )}
      </div>
    </div>
  );
});
