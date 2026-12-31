// What a person's Edit Sound is followed by when the editor holds edits of another sound element (07 §9.1; SI-288; M8
// design note 6 §1): the kernel refuses the open with `sound.editorDirty`, and the window asks whether to commit those
// edits or discard them first, then opens the editor on the element asked for. Cancel (the default, D-49) leaves the
// editor and its edits as they were. An agent's call does not come through here: it closes the editor itself.
//
// Import Sound… (07 §2.1, §4; M8 design note 2): the window's file chooser fills `path`, filtered to the sound formats
// with an "all files" choice; a file past D1's bound (an hour, or 2 GB decoded) is refused with `sound.tooLarge` until
// the person chooses to continue, which sends it again with `allowLarge` (07 §2.2, line 859).
import type { ColourFlowContext } from '../colour/colourFlows';
import type { Envelope } from '../ipc';

type Params = Record<string, unknown>;

/** The message's id (its help line: `help.rs`). */
export const EDITOR_DIRTY = 'sound.editorDirty';

async function nameOf(cx: ColourFlowContext, elementId: unknown): Promise<string> {
  if (typeof elementId !== 'string') return 'another sound element';
  const env = await cx.services.engine.run('element.get', { elementId }).done;
  const name = (env.result as { name?: unknown } | undefined)?.name;
  return env.status === 'ok' && typeof name === 'string' ? name : 'another sound element';
}

/** The message's id of D1's large-file warning (07 §2.2). */
export const TOO_LARGE = 'sound.tooLarge';

/** The sound import's file chooser (07 §2.1): the formats 07 names and the decoder reads, then every file. */
export const SOUND_FILTERS = [
  {
    name: 'Sound files',
    extensions: ['wav', 'aif', 'aiff', 'aifc', 'mp3', 'm4a', 'au', 'snd', 'flac', 'ogg'],
  },
  { name: 'All files', extensions: ['*'] },
];

function minutes(details: unknown): string {
  const d = (details as { durationSec?: unknown } | undefined)?.durationSec;
  return typeof d === 'number' && Number.isFinite(d) ? `${Math.round(d / 60)} minutes` : 'very long';
}

async function importSound(p: Params, cx: ColourFlowContext): Promise<Envelope | null> {
  const q: Params = { ...p };
  if (q['path'] === undefined) {
    const path = await cx.services.engine
      .pickPath({ kind: 'open', title: 'Import Sound', filters: SOUND_FILTERS })
      .catch(() => null);
    if (!path) return null;
    q['path'] = path;
  }
  if (q['allowLarge'] !== undefined) return cx.run('sound.import', q);
  const first = await cx.run('sound.import', q, [TOO_LARGE]);
  // The hard bound is refused with the same code and no `allowLarge` to give: a failure the window shows as it is.
  const details = first.status === 'error' ? (first.error?.details as Params | undefined) : undefined;
  if (first.status !== 'error' || first.error?.code !== TOO_LARGE || details?.['allowLarge'] !== false) {
    if (first.status === 'error' && first.error?.code === TOO_LARGE)
      await cx.messages.failure(first, 'sound.import');
    return first;
  }
  const a = await cx.messages.show({
    severity: 'warning',
    messageId: TOO_LARGE,
    title: 'Import Sound',
    text: `The sound is ${minutes(details)} long. A sound this large uses much memory and is better split into shorter files. Import it anyway?`,
    // Continuing uses much memory: the question defaults to Cancel (D-49).
    buttons: [
      { id: 'continue', label: 'Import Anyway' },
      { id: 'cancel', label: 'Cancel', role: 'cancel' },
    ],
  });
  if (a.button !== 'continue') return null;
  return cx.run('sound.import', { ...q, allowLarge: true });
}

/** The flow of `command`, or null when the command has none (it then runs as it is). */
export function soundFlow(
  command: string,
  p: Params,
  cx: ColourFlowContext,
): Promise<Envelope | null> | null {
  if (command === 'sound.import') return importSound(p, cx);
  if (command !== 'sound.editor.open') return null;
  return (async () => {
    const first = await cx.run(command, { ...p }, [EDITOR_DIRTY]);
    if (first.status !== 'error' || first.error?.code !== EDITOR_DIRTY) return first;
    const details = first.error.details as { elementId?: unknown } | undefined;
    const name = await nameOf(cx, details?.elementId);
    const a = await cx.messages.show({
      severity: 'question',
      messageId: 'sound.editorDirty',
      title: 'Edit Sound',
      text: `The sound element editor holds edits of \u201c${name}\u201d. Commit them or discard them before editing another sound element.`,
      // Discard loses edits: the question defaults to Cancel (D-49).
      buttons: [
        { id: 'commit', label: 'Commit' },
        { id: 'discard', label: 'Discard', role: 'destructive' },
        { id: 'cancel', label: 'Cancel', role: 'cancel' },
      ],
    });
    if (a.button !== 'commit' && a.button !== 'discard') return null;
    const closed = await cx.run('sound.editor.close', { commit: a.button === 'commit' });
    if (closed.status !== 'ok') return closed;
    return cx.run(command, { ...p });
  })();
}
