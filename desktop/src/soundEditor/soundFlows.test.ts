// SI-288 (M8 design note 6 §1): Edit Sound while the editor holds another element's edits asks Commit, Discard or
// Cancel; the answer closes the editor that way and opens it on the element asked for, or changes nothing.
import { describe, expect, it } from 'vitest';

import type { ColourFlowContext } from '../colour/colourFlows';
import type { Envelope } from '../ipc';
import type { MessageSpec } from '../shell/messagesApi';
import { EDITOR_DIRTY, soundFlow } from './soundFlows';

const ok = (result: unknown = {}): Envelope =>
  ({ status: 'ok', result, warnings: [], documentRev: null }) as unknown as Envelope;
const dirty = (): Envelope =>
  ({
    status: 'error',
    error: {
      code: EDITOR_DIRTY,
      message: 'the sound element editor holds edits of another element',
      details: { elementId: 'el_dlg', needs_confirmation: { reason: EDITOR_DIRTY } },
    },
    warnings: [],
  }) as unknown as Envelope;

function context(answer: string, dirtyFirst = true) {
  const ran: [string, Record<string, unknown>, readonly string[] | undefined][] = [];
  const asked: MessageSpec[] = [];
  let opens = 0;
  const cx = {
    services: {
      engine: {
        run: (command: string) => ({
          done: Promise.resolve(command === 'element.get' ? ok({ name: 'Dialogue' }) : ok()),
        }),
      },
    },
    dialogs: {},
    messages: {
      show: (spec: MessageSpec) => {
        asked.push(spec);
        return Promise.resolve({ button: answer, suppress: false });
      },
    },
    run: (command: string, params: Record<string, unknown>, handled?: readonly string[]) => {
      ran.push([command, params, handled]);
      if (command === 'sound.editor.open') {
        opens += 1;
        return Promise.resolve(dirtyFirst && opens === 1 ? dirty() : ok({ editorId: 'sound-editor-2' }));
      }
      return Promise.resolve(ok());
    },
    sendTyped: () => Promise.reject(new Error('not used')),
  } as unknown as ColourFlowContext;
  return { cx, ran, asked };
}

const OPEN = { elementId: 'el_new' };

describe('Edit Sound with another element’s edits held (SI-288)', () => {
  it('asks, naming the element, with Cancel the default', async () => {
    const { cx, ran, asked } = context('cancel');
    expect(await soundFlow('sound.editor.open', OPEN, cx)).toBeNull();
    expect(asked).toHaveLength(1);
    expect(asked[0]?.messageId).toBe(EDITOR_DIRTY);
    expect(asked[0]?.text).toContain('“Dialogue”');
    expect(asked[0]?.buttons?.map((b) => [b.id, b.role ?? null])).toEqual([
      ['commit', null],
      ['discard', 'destructive'],
      ['cancel', 'cancel'],
    ]);
    // The refusal is the flow's to answer, not a failure message; Cancel sends nothing more.
    expect(ran).toEqual([['sound.editor.open', OPEN, [EDITOR_DIRTY]]]);
  });

  it.each([
    ['commit', true],
    ['discard', false],
  ])('%s closes the editor that way, then opens it on the element asked for', async (answer, commit) => {
    const { cx, ran } = context(answer);
    const env = await soundFlow('sound.editor.open', OPEN, cx);
    expect(env?.status).toBe('ok');
    expect(ran.map(([c, p]) => [c, p])).toEqual([
      ['sound.editor.open', OPEN],
      ['sound.editor.close', { commit }],
      ['sound.editor.open', OPEN],
    ]);
  });

  it('opens at once when the editor holds nothing; other commands have no flow', async () => {
    const { cx, ran, asked } = context('cancel', false);
    expect((await soundFlow('sound.editor.open', OPEN, cx))?.status).toBe('ok');
    expect(asked).toEqual([]);
    expect(ran).toHaveLength(1);
    expect(soundFlow('sound.editor.close', { commit: true }, cx)).toBeNull();
  });
});
