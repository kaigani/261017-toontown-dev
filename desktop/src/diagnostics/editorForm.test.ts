// The layout check judges one form from its start to its end (ruling G-43): the main window opens the next swatch when
// it likes, also while a name stands refused. The page here is the editor window's, as far as the check touches it.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { judgeForm, shownForm, type EditorForm } from './editorForm';

// jsdom lays nothing out: the rules have a test of their own.
vi.mock('./layoutRules', () => ({ layoutProblems: () => ({ controls: 4, problems: [] }) }));

const at = (id: string) => document.querySelector<HTMLElement>(`[data-tt-id="${id}"]`);
const field = (prefix: string) => at(`${prefix}.name`) as HTMLInputElement;
let pressed: string[] = [];

/** The editor with a swatch: `ready` says when its refusal comes (never: null). */
function show(prefix: 'colourEditor' | 'textureProperties', name: string, refuseAfter: number | null = 0) {
  document.body.innerHTML = `
    <div data-tt-id="${prefix}">
      <input data-tt-id="${prefix}.name" ${name === '' ? 'disabled' : ''} />
      ${prefix === 'colourEditor' ? '<select data-tt-id="colourEditor.kind"><option value="solid"></option></select>' : ''}
      <span></span>
      <button data-tt-id="${prefix}.cancel">Cancel</button><button data-tt-id="${prefix}.ok">OK</button>
    </div>`;
  const input = field(prefix);
  input.value = name;
  const line = document.querySelector('span');
  const refuse = () => {
    pressed.push(input.value);
    if (refuseAfter === null || input.value !== '') return;
    setTimeout(() => {
      line?.setAttribute(
        'data-tt-id',
        prefix === 'colourEditor' ? `${prefix}.name.refusal` : `${prefix}.refusal`,
      );
    }, refuseAfter);
  };
  input.addEventListener('input', () => {
    if (input.value !== '') line?.removeAttribute('data-tt-id');
  });
  if (prefix === 'colourEditor') input.addEventListener('keydown', refuse);
  else at(`${prefix}.ok`)?.addEventListener('click', refuse);
}

const form = (): EditorForm => {
  const f = shownForm();
  if (!f) throw new Error('no form is shown');
  return f;
};

beforeEach(() => {
  pressed = [];
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
});
afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/** The answer, and how long it took. */
async function judged(f: EditorForm) {
  const from = performance.now();
  const out: { answer: Awaited<ReturnType<typeof judgeForm>>; ms: number }[] = [];
  void judgeForm(f).then((answer) => out.push({ answer, ms: performance.now() - from }));
  for (let i = 0; i < 600 && out.length === 0; i += 1) await vi.advanceTimersByTimeAsync(50);
  const [first] = out;
  if (!first) throw new Error('no answer in 30 s');
  return first;
}

describe.each(['colourEditor', 'textureProperties'] as const)('%s', (prefix) => {
  it('is judged with its name refused, and the name is put back', async () => {
    show(prefix, 'Cloth', 120);
    const { answer, ms } = await judged(form());
    expect(answer).not.toBeNull();
    expect(pressed).toEqual(['']);
    expect(field(prefix).value).toBe('Cloth');
    expect(ms).toBeLessThan(1000);
  });

  it.each([
    ['before the refusal comes', 100, null],
    ['while the refusal stands', 120, 0],
    ['before anything is pressed', 20, 0],
  ] as const)('ends at once, with no answer, when another form is shown %s', async (_, after, refusal) => {
    show(prefix, 'Cloth', refusal);
    const f = form();
    setTimeout(() => {
      show('colourEditor', 'Flat');
    }, after);
    const { answer, ms } = await judged(f);
    expect(answer).toBeNull();
    expect(ms).toBeLessThan(1000);
    expect(field('colourEditor').value).toBe('Flat');
    expect(form().name).toBe('Flat');
  });

  it('says so when the form stays and its refusal never comes', async () => {
    show(prefix, 'Cloth', null);
    const { answer, ms } = await judged(form());
    expect(answer?.problems.map((p) => p.detail)).toContain(
      `waited for ${prefix === 'colourEditor' ? 'colourEditor.name.refusal' : 'textureProperties.refusal'}`,
    );
    expect(ms).toBeGreaterThan(20_000);
  });

  it('is not judged, and its OK not pressed, before its swatch has been read', () => {
    show(prefix, '');
    expect(shownForm()).toBeNull();
  });
});

it('types nothing into another swatch that the same form shows', async () => {
  show('colourEditor', 'Fade', null);
  const f = form();
  const input = field('colourEditor');
  setTimeout(() => {
    input.disabled = true;
  }, 100);
  setTimeout(() => {
    input.disabled = false;
    input.value = 'Flat';
  }, 130);
  const { answer, ms } = await judged(f);
  expect(answer).toBeNull();
  expect(ms).toBeLessThan(1000);
  expect(input.value).toBe('Flat');
});
