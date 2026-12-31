// The colour editor before a quit or a project close (M7 ruling G-25 item 11; design note 3 §4.2). The editor is another
// window and its pending value is not the kernel's (ruling G-5 condition 1), so the document does not say it is there:
// a command that replaces or closes the project first closes the editor, which commits what it shows as any close does
// (03 §6.3), and only then is the unsaved-changes question asked, of a document that holds the edit.
import type { EngineApi, Envelope } from '../ipc';

/** How long the editor's window is waited for, at most: the host closes a window that does not answer after 2 s and
 *  clears what it previewed, so this is past it. */
export const SETTLE_MS = 2500;

/** Closes an open colour editor with its edit committed and waits until it is in; answers whether one was open. The
 *  editor's window relays `null` for its colour once its commit has been answered (with no edit, at once). */
export async function settleColourEditor(
  engine: EngineApi,
  run: (command: string, params: Record<string, unknown>) => Promise<Envelope>,
): Promise<boolean> {
  const target = (await engine.colourEditorTarget?.().catch(() => null)) ?? null;
  if (target === null) return false;
  let settled: () => void = () => undefined;
  const done = new Promise<void>((resolve) => {
    settled = resolve;
  });
  const off = await engine.onColourPreview?.((p) => {
    if (p.colourId === target.colourId && p.value === null) settled();
  });
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const env = await run('colour.editor.close', { commit: true });
    if (env.status === 'ok')
      await Promise.race([
        done,
        new Promise<void>((resolve) => {
          timer = setTimeout(resolve, SETTLE_MS);
        }),
      ]);
  } finally {
    clearTimeout(timer);
    off?.();
  }
  return true;
}
