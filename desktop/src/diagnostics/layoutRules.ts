// What a person must be able to see of a control (M7 ruling G-28 item 4): it has a size, a visible name, and can be
// brought wholly into its window with nothing over its middle. The layout check (`LayoutCheck.tsx`) runs this over
// every dialog and window of M7 C7.1, in the running application, so it needs a page that lays out. Not product code.

export interface LayoutProblem {
  readonly id: string;
  readonly rule: 'size' | 'label' | 'outside' | 'covered' | 'sideways';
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

/** Not drawn on purpose: `display: none` or `visibility: hidden`, on it or around it. */
function hidden(el: Element): boolean {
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
    const detail = `${String(a.scrollWidth)} wide in ${String(a.clientWidth)}`;
    return [{ id: nameOf(root), rule: 'sideways', detail }];
  }
  return [];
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
