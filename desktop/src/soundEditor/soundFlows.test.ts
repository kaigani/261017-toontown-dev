// SI-288 (M8 design note 6 §1): Edit Sound while the editor holds another element's edits asks Commit, Discard or
// Cancel; the answer closes the editor that way and opens it on the element asked for, or changes nothing.
import { describe, expect, it } from 'vitest';

import type { ColourFlowContext } from '../colour/colourFlows';
import type { Envelope } from '../ipc';
import type { MessageSpec } from '../shell/messagesApi';
import { EDITOR_DIRTY, SOUND_FILTERS, soundFlow, TOO_LARGE } from './soundFlows';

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
    expect(asked[0]?.text).toContain('\u201cDialogue\u201d');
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

// 07 §2.1, §2.2 (D1): Import Sound… chooses a file through the window's chooser, filtered to the sound formats with every
// file offered too; a file past D1's bound is refused until the person continues, which sends `allowLarge`.
const refusedLarge = (allowLarge: boolean | undefined): Envelope =>
  ({
    status: 'error',
    error: {
      code: TOO_LARGE,
      message: 'the sound is 61 minutes long; large sounds use much memory',
      details: {
        path: 'C:/s/long.wav',
        durationSec: 3660,
        ...(allowLarge === undefined ? {} : { allowLarge }),
      },
    },
    warnings: [],
  }) as unknown as Envelope;

function importing(picked: string | null, first: Envelope, answer = 'cancel') {
  const ran: [string, Record<string, unknown>, readonly string[] | undefined][] = [];
  const asked: MessageSpec[] = [];
  const picks: unknown[] = [];
  const failures: Envelope[] = [];
  const cx = {
    services: {
      engine: {
        pickPath: (request: unknown) => {
          picks.push(request);
          return Promise.resolve(picked);
        },
      },
    },
    dialogs: {},
    messages: {
      show: (spec: MessageSpec) => {
        asked.push(spec);
        return Promise.resolve({ button: answer, suppress: false });
      },
      failure: (env: Envelope) => {
        failures.push(env);
        return Promise.resolve();
      },
    },
    run: (command: string, params: Record<string, unknown>, handled?: readonly string[]) => {
      ran.push([command, params, handled]);
      return Promise.resolve(ran.length === 1 ? first : ok({ elementId: 'el_s' }));
    },
    sendTyped: () => Promise.reject(new Error('not used')),
  } as unknown as ColourFlowContext;
  return { cx, ran, asked, picks, failures };
}

describe('Import Sound… (07 §2.1, §2.2)', () => {
  it('chooses the file with the sound formats and every file offered, then imports it where the control said', async () => {
    const { cx, ran, picks } = importing('C:/s/voice.wav', ok({ elementId: 'el_s' }));
    expect((await soundFlow('sound.import', { elementId: 'el_s', frame: 4 }, cx))?.status).toBe('ok');
    expect(picks).toEqual([{ kind: 'open', title: 'Import Sound', filters: SOUND_FILTERS }]);
    expect(SOUND_FILTERS[0]?.extensions).toEqual(
      expect.arrayContaining(['wav', 'aif', 'aiff', 'aifc', 'mp3', 'm4a', 'au', 'snd']),
    );
    expect(SOUND_FILTERS[SOUND_FILTERS.length - 1]).toEqual({ name: 'All files', extensions: ['*'] });
    expect(ran).toEqual([
      ['sound.import', { elementId: 'el_s', frame: 4, path: 'C:/s/voice.wav' }, [TOO_LARGE]],
    ]);
  });

  it('sends nothing when the chooser is cancelled', async () => {
    const { cx, ran } = importing(null, ok());
    expect(await soundFlow('sound.import', {}, cx)).toBeNull();
    expect(ran).toEqual([]);
  });

  it.each([
    ['continue', true],
    ['cancel', false],
  ])('past D1 asks, with Cancel the default; %s', async (answer, again) => {
    const { cx, ran, asked, failures } = importing('C:/s/long.wav', refusedLarge(false), answer);
    const env = await soundFlow('sound.import', {}, cx);
    expect(asked).toHaveLength(1);
    expect(asked[0]?.messageId).toBe(TOO_LARGE);
    expect(asked[0]?.text).toContain('61 minutes');
    expect(asked[0]?.buttons?.map((b) => [b.id, b.role ?? null])).toEqual([
      ['continue', null],
      ['cancel', 'cancel'],
    ]);
    expect(failures).toEqual([]);
    expect(ran.map(([c, p]) => [c, p])).toEqual([
      ['sound.import', { path: 'C:/s/long.wav' }],
      ...(again ? [['sound.import', { path: 'C:/s/long.wav', allowLarge: true }]] : []),
    ]);
    expect(env === null).toBe(!again);
  });

  it('past the hard bound shows the failure and asks nothing', async () => {
    const refused = refusedLarge(undefined);
    const { cx, ran, asked, failures } = importing('C:/s/huge.wav', refused, 'continue');
    expect(await soundFlow('sound.import', {}, cx)).toBe(refused);
    expect(asked).toEqual([]);
    expect(failures).toEqual([refused]);
    expect(ran).toHaveLength(1);
  });

  it('a path given is imported without the chooser', async () => {
    const { cx, ran, picks } = importing('C:/s/other.wav', ok());
    await soundFlow('sound.import', { path: 'C:/s/given.wav' }, cx);
    expect(picks).toEqual([]);
    expect(ran.map(([c, p]) => [c, p])).toEqual([['sound.import', { path: 'C:/s/given.wav' }]]);
  });
});
