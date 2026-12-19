// What a person's Edit Sound is followed by when the editor holds edits of another sound element (07 §9.1; SI-288; M8
// design note 6 §1): the kernel refuses the open with `sound.editorDirty`, and the window asks whether to commit those
// edits or discard them first, then opens the editor on the element asked for. Cancel (the default, D-49) leaves the
// editor and its edits as they were. An agent's call does not come through here: it closes the editor itself.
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

/** The flow of `command`, or null when the command has none (it then runs as it is). */
export function soundFlow(
  command: string,
  p: Params,
  cx: ColourFlowContext,
): Promise<Envelope | null> | null {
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
      text: `The sound element editor holds edits of “${name}”. Commit them or discard them before editing another sound element.`,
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
