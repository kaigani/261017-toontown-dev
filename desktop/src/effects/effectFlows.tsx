// What a person's `fx.create` is followed by (06 §2.5; design note 5 §3), and
// the preset commands that collect a value first (06 §3.7; M7 C7.2b, design note 5 §5.3): Save as Preset's name with its
// question about a taken one, Rename, Delete's confirmation, the files of Import and Export. The preset grid, its menus
// and a menu bar reach them through the actions' `perform`; a reference that already holds the value runs as it is.
import { answerOf, named, type ColourFlowContext } from '../colour/colourFlows';
import { freeName } from '../colour/colourModel';
import type { Envelope } from '../ipc';
import { showPropertiesPage } from '../panels/propertiesPage';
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

/** The flow of `command`, or null when the command has none (it then runs as it is). */
export function effectFlow(
  command: string,
  p: Params,
  cx: ColourFlowContext,
): Promise<Envelope | null> | null {
  const presets = async () => parsePresets(await answerOf(cx.services.engine.run('fx.preset.list', {})));
  switch (command) {
    case 'fx.create':
      return (async () => {
        const env = await cx.run(command, p);
        const made = (env.result as { effectIds?: unknown } | undefined)?.effectIds;
        const id: unknown = Array.isArray(made) ? made[0] : undefined;
        if (env.status !== 'ok' || typeof id !== 'string') return env;
        // The new effect becomes the current element and its page comes forward, as a click on a node does (F-138 item 2).
        await cx.run('element.current.set', { elementId: id });
        showPropertiesPage('element');
        if (env.warnings.some((w) => w.code === 'fx.notVisibleInDrawingMode'))
          cx.messages.status('The effect is made. It shows in scene-planning mode only.');
        return env;
      })();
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
            text: `You already have a preset named “${nameOf(env)}” for this effect type.`,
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
          text: `Delete the preset “${nameOf(asked)}”? This cannot be undone.`,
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
