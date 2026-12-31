// What a person must be able to see of a control (M7 ruling G-28 item 4): it has a size, a visible name, and can be
// brought wholly into its window with nothing over its middle. The layout check (`LayoutCheck.tsx`) runs this over
// every dialog and window of M7 C7.1, in the running application, so it needs a page that lays out. Not product code.

export interface LayoutProblem {
  readonly id: string;
  readonly rule: 'size' | 'label' | 'outside' | 'covered' | 'sideways' | 'cut' | 'overrun' | 'ten';
  readonly detail: string;
}

/** The least width and height of a control, and of a picture that shows a colour. */
export const LEAST = 8;
/** How far a name may stand from its control: beside it, in pixels, and above or below it. */
const BESIDE = 300;
const STACKED = 8;

const CONTROLS =
  'button, input, select, textarea, [role="button"], [data-tt-role="image"], [data-tt-role="canvas"]';

interface Box {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

const round = (b: Box) =>
  [b.left, b.top, b.right, b.bottom].map((n) => String(Math.round(n))).join(' ') + ' (left top right bottom)';

function nameOf(el: Element): string {
  return (
    el.getAttribute('data-tt-id') ?? `${el.tagName.toLowerCase()} "${el.textContent.trim().slice(0, 40)}"`
  );
}

/** Not drawn on purpose: `display: none` or `visibility: hidden`, on it or around it, or folded away. */
function hidden(el: Element): boolean {
  const folded = el.closest('details:not([open])');
  if (folded && el.closest('summary')?.parentElement !== folded) return true;
  for (let a: Element | null = el; a; a = a.parentElement) {
    const s = getComputedStyle(a);
    if (s.display === 'none') return true;
    if (a === el && s.visibility === 'hidden') return true;
  }
  return false;
}

/** The boxes of the text a person sees in `root`, outside the controls (a list's options and a button's own words name
 *  only themselves). */
function words(root: Element): { readonly box: Box; readonly text: string }[] {
  const out: { box: Box; text: string }[] = [];
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const text = (n.nodeValue ?? '').trim();
    const el = n.parentElement;
    if (text === '' || !el || el.closest('button, select, textarea, script, style') || hidden(el)) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    // Line by line: a name that wraps starts beside its control on its first line alone.
    for (const box of Array.from(range.getClientRects()))
      if (box.width > 0 && box.height > 0) out.push({ box, text });
  }
  return out;
}

const overlap = (a0: number, a1: number, b0: number, b1: number) => Math.min(a1, b1) - Math.max(a0, b0);

/** Whether a person reads a name for the control at `b`: before it on its row, after it for a box to tick, or close
 *  above or under it. */
function named(el: Element, b: Box, seen: ReturnType<typeof words>): boolean {
  if (el.tagName === 'BUTTON' && el.textContent.trim() !== '') return true;
  // A search field says what it is in itself while it is empty.
  if (el instanceof HTMLInputElement && el.type === 'search' && el.value === '' && el.placeholder !== '')
    return true;
  // A part of a named group (a gradient's stops): the group shows its name.
  const group = el.closest('[role="group"][aria-label], fieldset');
  const title =
    group?.tagName === 'FIELDSET'
      ? group.querySelector('legend')?.textContent.trim()
      : group?.getAttribute('aria-label')?.trim();
  if (
    group &&
    title &&
    seen.some((w) => w.text === title && overlap(w.box.top, w.box.bottom, ...edges(group)) > 0)
  )
    return true;
  const ticked = el instanceof HTMLInputElement && (el.type === 'checkbox' || el.type === 'radio');
  return seen.some(({ box: w }) => {
    if (overlap(w.top, w.bottom, b.top, b.bottom) > 0) {
      const before = b.left - w.right;
      const after = w.left - b.right;
      return (before >= -1 && before <= BESIDE) || (ticked && after >= -1 && after <= BESIDE);
    }
    if (overlap(w.left, w.right, b.left, b.right) <= 0) return false;
    const gap = w.bottom <= b.top ? b.top - w.bottom : w.top - b.bottom;
    return gap <= STACKED;
  });
}

function edges(el: Element): [number, number] {
  const r = el.getBoundingClientRect();
  return [r.top - STACKED, r.bottom + STACKED];
}

/** What cuts `el` off: the window, and every box around it that clips. A fixed element is cut by the window alone. */
function clip(el: Element): Box {
  let box: Box = { left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight };
  for (let a: Element | null = el; a; a = a.parentElement) {
    const s = getComputedStyle(a);
    if (a !== el && /(auto|scroll|hidden|clip)/.test(`${s.overflowX} ${s.overflowY}`)) {
      const r = a.getBoundingClientRect();
      box = {
        left: Math.max(box.left, r.left),
        top: Math.max(box.top, r.top),
        right: Math.min(box.right, r.right),
        bottom: Math.min(box.bottom, r.bottom),
      };
    }
    if (s.position === 'fixed') break;
  }
  return box;
}

/** What `root` scrolls in, when it must be scrolled sideways to be read: a page that has the room of its panel fits it. */
export function sideways(root: Element): LayoutProblem[] {
  for (let a: Element | null = root; a; a = a.parentElement) {
    if (!/(auto|scroll)/.test(getComputedStyle(a).overflowX)) continue;
    if (a.scrollWidth <= a.clientWidth + 1) return [];
    // Of what reaches farthest, the innermost: usually the cause.
    const ends = Array.from(root.querySelectorAll('*'), (el) => ({
      el,
      at: el.getBoundingClientRect().right,
    }));
    const last = ends.reduce<(typeof ends)[number] | null>(
      (far, e) => (far && far.at > e.at ? far : e),
      null,
    );
    const by = last ? `, by ${nameOf(last.el)}` : '';
    const detail = `${String(a.scrollWidth)} wide in ${String(a.clientWidth)}${by}`;
    return [{ id: nameOf(root), rule: 'sideways', detail }];
  }
  return [];
}

/** The words of `root` a person cannot read whole: a control lies over a part of them, or a box around them cuts them
 *  off (ruling G-47 item 11). What only has to be scrolled to is not cut. */
export function cutWords(root: Element): LayoutProblem[] {
  const controls = Array.from(root.querySelectorAll(CONTROLS))
    .filter((el) => !hidden(el))
    .map((el) => ({ id: nameOf(el), box: el.getBoundingClientRect() }));
  const problems: LayoutProblem[] = [];
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const text = (n.nodeValue ?? '').trim();
    const el = n.parentElement;
    // A control's own words (a list's choices, a button's) are its own.
    if (text === '' || !el || el.closest(`${CONTROLS}, script, style`) || hidden(el)) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    const id = `"${text.slice(0, 40)}"`;
    for (const w of Array.from(range.getClientRects())) {
      const over = controls.find(
        (c) =>
          overlap(w.left, w.right, c.box.left, c.box.right) > 1 &&
          overlap(w.top, w.bottom, c.box.top, c.box.bottom) > 2,
      );
      if (over) {
        problems.push({ id, rule: 'cut', detail: `under ${over.id}` });
        break;
      }
      let by: Element | null = null;
      for (let a: Element | null = el; a && a !== root && !by; a = a.parentElement) {
        const r = a.getBoundingClientRect();
        if (
          /(hidden|clip)/.test(getComputedStyle(a).overflowX) &&
          (w.right > r.right + 1 || w.left < r.left - 1)
        )
          by = a;
      }
      if (by) {
        problems.push({ id, rule: 'cut', detail: `by ${nameOf(by)}` });
        break;
      }
    }
  }
  return problems;
}

/** The controls whose own words run past them (ruling G-64 item 2: a particle type's name past its button). Words a box
 *  inside the control cuts off on purpose, with an ellipsis and the whole name in its title, are not counted. */
export function overruns(root: Element): LayoutProblem[] {
  const problems: LayoutProblem[] = [];
  for (const el of Array.from(root.querySelectorAll('button'))) {
    if (hidden(el)) continue;
    const b = el.getBoundingClientRect();
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let past = 0;
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if ((n.nodeValue ?? '').trim() === '') continue;
      let clipped = false;
      for (let a = n.parentElement; a && a !== el && !clipped; a = a.parentElement)
        clipped = /(hidden|clip)/.test(getComputedStyle(a).overflowX);
      if (clipped) continue;
      const range = document.createRange();
      range.selectNodeContents(n);
      for (const w of Array.from(range.getClientRects()))
        past = Math.max(past, w.right - b.right, b.left - w.left, w.bottom - b.bottom, b.top - w.top);
    }
    if (past > 1)
      problems.push({
        id: nameOf(el),
        rule: 'overrun',
        detail: `its words run ${String(Math.round(past))} px past it`,
      });
  }
  return problems;
}

/** Whether the first ten of `buttons` (all, if fewer) lie wholly inside what a person sees of them (06 §3.7: at least
 *  ten preset buttons of a particle type without scrolling; ruling G-64 item 2). `at: 'top'` judges the page as it opens,
 *  scrolled to its top; `at: 'heading'` with `heading` at the top of the view, where the group is scrolled to. The page
 *  is put back where it was. */
export function tenInView(
  name: string,
  heading: Element,
  buttons: readonly Element[],
  at: 'top' | 'heading',
): LayoutProblem[] {
  const ten = buttons.slice(0, 10);
  let view: Element | null = heading.parentElement;
  while (view && !/(auto|scroll)/.test(getComputedStyle(view).overflowY)) view = view.parentElement;
  if (!view) return [{ id: name, rule: 'ten', detail: 'no view scrolls the page' }];
  const was = view.scrollTop;
  if (at === 'top') view.scrollTop = 0;
  else view.scrollTop += heading.getBoundingClientRect().top - view.getBoundingClientRect().top;
  const c = clip(ten[0] ?? heading);
  const inside = ten.filter((el) => {
    const b = el.getBoundingClientRect();
    return b.left >= c.left - 1 && b.top >= c.top - 1 && b.right <= c.right + 1 && b.bottom <= c.bottom + 1;
  }).length;
  view.scrollTop = was;
  if (ten.length >= Math.min(10, buttons.length) && inside === ten.length && ten.length > 0) return [];
  const where = at === 'top' ? 'with the page at its top' : 'with its heading at the top';
  // What the layout gave, so that a failure on a runner says why (ruling G-70 item 4).
  const tops = ten.map((el) => Math.round(el.getBoundingClientRect().top));
  const rowsOf = new Set(tops).size;
  const first = ten[0]?.getBoundingClientRect();
  const picture = ten[0]?.querySelector('img, .preset-blank');
  const gave = `${String(rowsOf)} rows, a button ${String(Math.round(first?.height ?? 0))} high, the heading ${String(Math.round(heading.getBoundingClientRect().height))}, pictures ${picture ? getComputedStyle(picture).width : 'none'} wide, the panel ${String(Math.round(view.clientHeight))} high`;
  return [
    {
      id: name,
      rule: 'ten',
      detail: `${String(inside)} of the first ${String(ten.length)} presets show ${where}, in a view ${String(Math.round(c.bottom - c.top))} high and ${String(Math.round(c.right - c.left))} wide, the window ${String(window.innerWidth)} x ${String(window.innerHeight)}; ${gave}`,
    },
  ];
}

/** The main window's view as the layout check's rows need it (rulings G-69 item 4, G-70 item 4): `height` high, which
 *  is judged; the width it was given is said, not judged. */
export function mainViewProblems(given: { width: number; height: number }, height: number): LayoutProblem[] {
  return given.height === height
    ? []
    : [
        {
          id: 'main',
          rule: 'size',
          detail: `${String(given.width)} x ${String(given.height)}, not ${String(height)} high`,
        },
      ];
}

/** The boxes to tick whose own words do not start beside them (ruling G-47 item 11). */
export function partedTicks(root: Element): LayoutProblem[] {
  const ticks = Array.from(root.querySelectorAll('label input[type="checkbox"], label input[type="radio"]'));
  return ticks.flatMap((el) => {
    const label = el.closest('label');
    const words_ = label && !hidden(el) ? words(label) : [];
    const b = el.getBoundingClientRect();
    const beside = words_.some(
      ({ box: w }) => overlap(w.top, w.bottom, b.top, b.bottom) > 0 && w.left >= b.right - 1,
    );
    return words_.length === 0 || beside
      ? []
      : [{ id: nameOf(el), rule: 'label' as const, detail: 'its words do not stand beside it' }];
  });
}

/** The problems of every control in `root`, after scrolling each into view. `names: false` leaves out the label rule (a
 *  toolbar or panel that other rules judge). */
export function layoutProblems(root: Element, names = true): { controls: number; problems: LayoutProblem[] } {
  const problems: LayoutProblem[] = [];
  let controls = 0;
  for (const el of Array.from(root.querySelectorAll(CONTROLS))) {
    if (hidden(el)) continue;
    controls += 1;
    const id = nameOf(el);
    el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    const b = el.getBoundingClientRect();
    if (b.width < LEAST || b.height < LEAST) {
      problems.push({
        id,
        rule: 'size',
        detail: `${String(Math.round(b.width))} x ${String(Math.round(b.height))}`,
      });
      continue;
    }
    const c = clip(el);
    if (b.left < c.left - 1 || b.top < c.top - 1 || b.right > c.right + 1 || b.bottom > c.bottom + 1)
      problems.push({ id, rule: 'outside', detail: `${round(b)} in ${round(c)}` });
    else {
      const top = document.elementFromPoint((b.left + b.right) / 2, (b.top + b.bottom) / 2);
      if (!top || !(el.contains(top) || top.contains(el)))
        problems.push({ id, rule: 'covered', detail: top ? nameOf(top) : 'nothing there' });
    }
    if (names && el.getAttribute('data-tt-role') !== 'canvas' && !named(el, b, words(root)))
      problems.push({ id, rule: 'label', detail: 'no visible name beside, above or under it' });
  }
  return { controls, problems };
}
