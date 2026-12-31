// The layout check's rows of M8 C8.1b's sound panels: the Properties page of a sound element (with the other pages,
// `propertiesLayout.ts`) and the Sound element editor docked, a placement selected so every field, transport and the
// properties line show. The editor's sound is the sync receipt's click track, written beside the report by the host.
// Not product code.
import type { HostApi } from '../ipc';
import type { EffectLayoutTools } from './effectLayout';
import { cutWords, layoutProblems, sideways } from './layoutRules';
import { until } from './waiting';

export interface SoundShown {
  readonly elementId: string;
  readonly placementId: string;
}

/** A sound element with one placement of the host's click track, or null without a folder to write it in. */
export async function layoutSound(
  t: EffectLayoutTools,
  host: HostApi,
  dir: string | null,
): Promise<SoundShown | null> {
  if (dir === null) return null;
  const path = await host.timingSyncPrepare(dir);
  const r = await t.run('sound.import', { path, newElementName: 'Clicks', frame: 1 });
  const elementId = r['elementId'];
  const placementId = r['placementId'];
  if (typeof elementId !== 'string' || typeof placementId !== 'string')
    throw new Error('sound.import answered no element or placement');
  return { elementId, placementId };
}

export async function soundLayoutRows(
  t: EffectLayoutTools,
  made: SoundShown | null,
  at: string,
): Promise<void> {
  await t.row(`Sound element editor, docked${at}`, async () => {
    if (made === null) throw new Error('no folder to write the sound in (the plan has no dir)');
    await t.run('sound.editor.open', { elementId: made.elementId, placementId: made.placementId });
    await t.run('window.panel.set', { panelId: 'soundEditor', visible: true, floating: false, focus: true });
    const root = await t.settled('soundEditor');
    // The properties line names the format once the asset's read has answered.
    await until('the sound editor’s properties line', () => (root.textContent.includes('kHz') ? root : null));
    const { controls, problems } = layoutProblems(root, false);
    const found = { controls, problems: [...problems, ...sideways(root), ...cutWords(root)] };
    await t.run('sound.editor.close', { commit: false });
    return found;
  });
  // The rows after these find the dock as they left it.
  await t.run('window.panel.set', { panelId: 'soundEditor', visible: false });
  await t.run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
}
