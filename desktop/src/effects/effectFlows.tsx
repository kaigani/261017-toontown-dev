// What a person's creation of an effect is followed by (06 §2.5; design note 5 §3), and the preset commands that collect a value first (06 §3.7; M7 C7.2b, design note 5 §5.3): Save as Preset's name with its
// question about a taken one, Rename, Delete's confirmation, the files of Import and Export. The preset grid, its menus
// and a menu bar reach them through the actions' `perform`; a reference that already holds the value runs as it is.
import { answerOf, named, type ColourFlowContext } from '../colour/colourFlows';
import { freeName } from '../colour/colourModel';
import type { EngineApi, Envelope } from '../ipc';
import { showPropertiesPage } from '../panels/propertiesPage';
import { isEffect } from './effectRow';
import { elementTypeOf } from './effectTools';
import { parsePresets } from './presetModel';

type Params = Record<string, unknown>;

const PRESET_FILTERS = [
  { name: 'Preset files', extensions: ['json'] },
  { name: 'All files', extensions: ['*'] },
];

const nameOf = (env: Envelope): string => {
  const c = (env.result as { consequences?: { name?: unknown } } | undefined)?.consequences;
  return typeof c?.name === 'string' ? c.name : 'this preset';
};

/** How a person gets to see an effect that was made in Drawing Mode (06 lines 148-151): the menu's own words. */
export const SEEN_IN_STAGING = 'Staging Mode only (View › Staging Mode)';

/**
 * What follows every command of a person that made an effect, whichever control sent it (06 §2.5; rulings G-47 items 7 and
 * 10): the effect is the current element and its page comes forward, as a click on a node does (F-138 item 2); made in Drawing
 * Mode, the status line says where it shows and how to get there. An agent's call does not come through here: it moves
 * no person's panels.
 */
export async function effectMade(
  command: string,
  p: Params,
  env: Envelope,
  engine: EngineApi,
  messages: ColourFlowContext['messages'],
): Promise<void> {
  const creates = command === 'fx.create' || command === 'element.create';
  if (!creates || env.status !== 'ok' || typeof p['type'] !== 'string' || !isEffect(elementTypeOf(p['type'])))
    return;
  const made = (env.result as { effectIds?: unknown } | undefined)?.effectIds;
  const id: unknown = Array.isArray(made) ? made[0] : undefined;
  // `element.create` makes what it created current itself; `fx.create` leaves that to its caller.
  if (typeof id === 'string') await engine.run('element.current.set', { elementId: id }).done;
  showPropertiesPage('element', engine);
  if (env.warnings.some((w) => w.code === 'fx.notVisibleInDrawingMode'))
    messages.status(`The effect is made. It shows in ${SEEN_IN_STAGING}.`);
}

/** What a command did to a particle block beside what it was asked for: its keyframes that went, a picture that is another
 *  one (06 §3.8.2; ruling G-31). A person reads it on the status line. */
const TOLD = new Set(['fx.keyframesDropped', 'fx.blockPictureChanged']);

export function particlesTold(env: Envelope, messages: ColourFlowContext['messages']): void {
  if (env.status !== 'ok') return;
  const lines = env.warnings
    .filter((w) => TOLD.has(w.code))
    .map((w) => `${w.message.charAt(0).toUpperCase()}${w.message.slice(1)}.`);
  if (lines.length > 0) messages.status(lines.join(' '));
}

/** The flow of `command`, or null when the command has none (it then runs as it is). */
export function effectFlow(
  command: string,
  p: Params,
  cx: ColourFlowContext,
): Promise<Envelope | null> | null {
  const presets = async () => parsePresets(await answerOf(cx.services.engine.run('fx.preset.list', {})));
  switch (command) {
    case 'fx.preset.create': {
      if (p['name'] !== undefined) return null;
      return (async () => {
        let name = freeName(
          'Preset',
          (await presets()).filter((x) => x.source === 'user').map((x) => x.name),
        );
        for (;;) {
          const asked: { name: string } = { name };
          const env = await named(cx, 'fx.savePreset', 'Save as Preset', name, command, p, asked);
          if (env?.status !== 'needs_confirmation') return env;
          name = asked.name;
          const a = await cx.messages.show({
            severity: 'question',
            messageId: 'fx.presetExists',
            title: 'Save as Preset',
            text: `You already have a preset named \u201c${nameOf(env)}\u201d for this effect type.`,
            // A destructive question defaults to Cancel (D-49).
            buttons: [
              { id: 'replace', label: 'Replace', role: 'destructive' },
              { id: 'keepBoth', label: 'Keep Both' },
              { id: 'cancel', label: 'Cancel', role: 'cancel' },
            ],
          });
          if (a.button === 'replace') return cx.run(command, { ...p, name, onConflict: 'replace' });
          if (a.button === 'keepBoth') return cx.run(command, { ...p, name, onConflict: 'rename' });
          // Cancel goes back to the name that was typed.
        }
      })();
    }
    case 'fx.preset.rename': {
      if (p['name'] !== undefined) return null;
      return (async () => {
        const current = (await presets()).find((x) => x.id === p['presetId'])?.name ?? '';
        return named(cx, 'fx.renamePreset', 'Rename Preset', current, command, p);
      })();
    }
    case 'fx.preset.delete': {
      if (p['confirm'] === true) return null;
      return (async () => {
        const asked = await cx.run(command, { ...p });
        if (asked.status !== 'needs_confirmation') return asked;
        const a = await cx.messages.show({
          severity: 'question',
          messageId: 'fx.deletePreset',
          title: 'Delete Preset',
          text: `Delete the preset \u201c${nameOf(asked)}\u201d? This cannot be undone.`,
          buttons: [
            { id: 'delete', label: 'Delete', role: 'destructive' },
            { id: 'cancel', label: 'Cancel', role: 'cancel' },
          ],
        });
        return a.button === 'delete' ? cx.run(command, { ...p, confirm: true }) : null;
      })();
    }
    case 'fx.preset.import': {
      if (typeof p['path'] === 'string') return null;
      return (async () => {
        const path = await cx.services.engine
          .pickPath({ kind: 'open', title: 'Import Presets', filters: PRESET_FILTERS })
          .catch(() => null);
        if (!path) return null;
        const env = await cx.run(command, { ...p, path });
        if (env.status !== 'ok') return env;
        const r = env.result as { presetIds?: unknown; skipped?: unknown } | undefined;
        const count = (v: unknown) => (Array.isArray(v) ? v.length : 0);
        const [added, skipped] = [count(r?.presetIds), count(r?.skipped)];
        const had = skipped === 0 ? '' : `; ${String(skipped)} you already had`;
        cx.messages.status(`Import Presets: ${String(added)} added${had}`);
        return env;
      })();
    }
    case 'fx.preset.export': {
      if (typeof p['path'] === 'string') return null;
      return (async () => {
        // The system's save choice asks before it answers an existing file: one question per operation (D-49 item 1).
        const path = await cx.services.engine
          .pickPath({ kind: 'save', title: 'Export Presets', filters: PRESET_FILTERS })
          .catch(() => null);
        return path ? cx.run(command, { ...p, path, overwrite: true }) : null;
      })();
    }
    default:
      return null;
  }
}
