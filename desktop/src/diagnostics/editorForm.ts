// The layout check's judgement of the form the colour editor's window shows (M7 C7.1b; rulings G-37 item 3 and G-43).
//
// The main window opens the next swatch when it has read an answer, which can be in the middle of the next judgement.
// What is judged is therefore one form: it has been read, it is shown from the start of the judgement to its end, and
// nothing is typed into or pressed in the one that takes its place.
import { layoutProblems, type LayoutProblem } from './layoutRules';
import { el, pause, until } from './waiting';

export interface EditorForm {
  readonly prefix: 'colourEditor' | 'textureProperties';
  readonly root: HTMLElement;
  readonly field: HTMLInputElement;
  /** `texture`, or the colour editor's own kind. */
  readonly kind: string;
  readonly name: string;
}

/** The form shown, once its swatch has been read: before that the name is empty and OK has nothing to keep, so an OK
 *  pressed there would close the window. */
export function shownForm(): EditorForm | null {
  const prefix = el('textureProperties') ? 'textureProperties' : 'colourEditor';
  const [root, field] = [el(prefix), el(`${prefix}.name`)];
  if (!root || !(field instanceof HTMLInputElement) || field.disabled || field.value === '') return null;
  const kind = el('colourEditor.kind');
  return {
    prefix,
    root,
    field,
    kind:
      prefix === 'textureProperties' ? 'texture' : kind instanceof HTMLSelectElement ? kind.value : 'none',
    name: field.value,
  };
}

/** Whether `form` is still the one shown, with `text` in its name. Another swatch in the same form brings its own name,
 *  and until it is read a field that cannot be typed into. */
const shows = (form: EditorForm, text: string) =>
  form.field.isConnected && !form.field.disabled && form.field.value === text;

/** Types `text` into the form's name. */
function type(form: EditorForm, text: string) {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(form.field, text);
  form.field.dispatchEvent(new Event('input', { bubbles: true }));
}

/** With its name refused, the editor's messages and buttons are all in the window as it is: nothing is scrolled to see
 *  them (ruling G-37 item 3). The name is put back. Null: another form took its place meanwhile. */
async function refusedButtons(form: EditorForm): Promise<LayoutProblem[] | null> {
  const { prefix } = form;
  const refusal = prefix === 'colourEditor' ? `${prefix}.name.refusal` : `${prefix}.refusal`;
  type(form, '');
  await pause(50);
  if (!shows(form, '')) return null;
  // The editor asks when the name is accepted; Texture Properties at OK, which an empty name cannot pass.
  if (prefix === 'colourEditor')
    form.field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  else el(`${prefix}.ok`)?.click();
  await until(refusal, () => el(refusal) ?? !shows(form, ''));
  await pause(100);
  if (!shows(form, '')) return null;
  const problems = ['cancel', 'ok', ...(prefix === 'textureProperties' ? ['refusal'] : [])].flatMap(
    (part): LayoutProblem[] => {
      const id = `${prefix}.${part}`;
      const r = el(id)?.getBoundingClientRect();
      const inside = r && r.top >= 0 && r.bottom <= window.innerHeight && r.right <= window.innerWidth;
      return inside ? [] : [{ id, rule: 'outside', detail: 'out of the window while a name is refused' }];
    },
  );
  type(form, form.name);
  await until(`${refusal} to go`, () => el(refusal) === null || !shows(form, form.name));
  return problems;
}

/** The form's controls, judged with its name refused and as it stands. Null: it is no longer the one shown. */
export async function judgeForm(
  form: EditorForm,
): Promise<{ controls: number; problems: LayoutProblem[] } | null> {
  const refused = await refusedButtons(form).catch((e: unknown): LayoutProblem[] => {
    if (shows(form, '')) type(form, form.name);
    return [{ id: 'name', rule: 'outside', detail: e instanceof Error ? e.message : String(e) }];
  });
  if (refused === null || !form.field.isConnected || form.field.value !== form.name) return null;
  const judged = layoutProblems(form.root);
  return { controls: judged.controls, problems: [...judged.problems, ...refused] };
}
