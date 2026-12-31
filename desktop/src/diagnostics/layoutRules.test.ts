// The layout check's rules (M7 ruling G-28 item 4). jsdom lays nothing out, so each element says its own box
// (`data-box="left top right bottom"`) and what lies at a point is the last element in the page whose box holds it.
// The check itself runs in the application (`LayoutCheck.tsx`), whose last row puts the first build's defects back.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cutWords, layoutProblems, mainViewProblems, partedTicks, sideways } from './layoutRules';

const rectOf = (el: Element | null): DOMRect => {
  const [l = 0, t = 0, r = 0, b = 0] = (el?.closest('[data-box]')?.getAttribute('data-box') ?? '')
    .split(' ')
    .map(Number);
  return new DOMRect(l, t, r - l, b - t);
};

beforeEach(() => {
  vi.stubGlobal(
    'DOMRect',
    class {
      right: number;
      bottom: number;
      constructor(
        readonly left: number,
        readonly top: number,
        readonly width: number,
        readonly height: number,
      ) {
        this.right = left + width;
        this.bottom = top + height;
      }
    },
  );
  Element.prototype.scrollIntoView = () => undefined;
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
    return rectOf(this);
  });
  Range.prototype.getClientRects = function (this: Range) {
    return [rectOf(this.startContainer.parentElement)] as unknown as DOMRectList;
  };
  document.elementFromPoint = (x, y) =>
    Array.from(document.querySelectorAll('[data-box]'))
      .filter((el) => {
        const r = rectOf(el);
        return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
      })
      .at(-1) ?? null;
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
});

/** The rules broken in a 400 by 300 dialog holding `html`, as `id: rule`. */
function broken(html: string): string[] {
  document.body.innerHTML = `<div id="d" data-box="0 0 400 300" style="overflow-x: hidden; overflow-y: hidden">${html}</div>`;
  const root = document.getElementById('d');
  if (!root) throw new Error('no dialog');
  return layoutProblems(root).problems.map((p) => `${p.id}: ${p.rule}`);
}

const field = (box: string, more = '') => `<input data-tt-id="f" data-box="${box}" ${more}>`;

describe('a page that must be scrolled sideways', () => {
  it.each([
    [314, 'auto', []],
    [315, 'auto', []],
    [320, 'auto', ['p: sideways, 320 wide in 314']],
    // Nothing scrolls sideways there.
    [320, 'visible', []],
  ])('%i px of a page in a panel of 314, overflow %s', (wide, overflow, expected) => {
    document.body.innerHTML = `<div id="s" style="overflow-x: ${overflow}; overflow-y: ${overflow}"><div data-tt-id="p"></div></div>`;
    const panel = document.getElementById('s');
    const root = panel?.firstElementChild;
    if (!panel || !root) throw new Error('no panel');
    Object.defineProperty(panel, 'scrollWidth', { value: wide });
    Object.defineProperty(panel, 'clientWidth', { value: 314 });
    expect(sideways(root).map((p) => `${p.id}: ${p.rule}, ${p.detail}`)).toEqual(expected);
  });
});

describe('the layout check', () => {
  it.each([
    ['before it on its row', `<span data-box="10 12 60 28">Red</span>${field('70 10 120 30')}`],
    ['close above it', `<span data-box="70 0 120 8">Red</span>${field('70 10 120 30')}`],
    [
      'after a box to tick',
      `${field('10 10 26 26', 'type="checkbox"')}<span data-box="30 10 80 26">Tile</span>`,
    ],
    ['in a button', '<button data-tt-id="f" data-box="10 10 60 30">OK</button>'],
    ['in an empty search field', field('10 10 60 30', 'type="search" placeholder="Search"')],
    [
      'as the visible title of its group',
      `<div role="group" aria-label="Gradient" data-box="10 10 300 60"><span data-box="10 10 60 24">Gradient</span>${field('200 40 230 56')}</div>`,
    ],
  ])('passes a control named %s', (_, html) => {
    expect(broken(html)).toEqual([]);
  });

  it.each([
    ['no size', field('70 10 72 30'), 'size'],
    ['no name', field('70 10 120 30'), 'label'],
    ['a name too far above it', `<span data-box="70 10 120 20">Red</span>${field('70 40 120 60')}`, 'label'],
    [
      'a name after it that is no tick box',
      `${field('10 10 60 30')}<span data-box="70 10 99 30">Red</span>`,
      'label',
    ],
    [
      'a group that does not show its name',
      `<div role="group" aria-label="Gradient" data-box="10 10 300 60">${field('200 40 230 56')}</div>`,
      'label',
    ],
    [
      'a side cut off by its dialog',
      `<span data-box="300 10 340 30">Red</span>${field('350 10 420 30')}`,
      'outside',
    ],
    [
      'something over its middle',
      `<span data-box="10 10 60 30">Red</span>${field('70 10 120 30')}<div data-tt-id="cover" data-box="80 0 130 40"></div>`,
      'covered',
    ],
  ])('refuses a control with %s', (_, html, rule) => {
    expect(broken(html)).toEqual([`f: ${rule}`]);
  });

  it('leaves out what is hidden on purpose', () => {
    expect(broken(`<div style="display: none">${field('0 0 0 0')}</div>`)).toEqual([]);
  });
});

describe('words that cannot be read whole (ruling G-47 item 11)', () => {
  const cut = (html: string) => {
    document.body.innerHTML = `<div id="d" data-box="0 0 160 300">${html}</div>`;
    const root = document.getElementById('d');
    if (!root) throw new Error('no page');
    return cutWords(root).map((p) => `${p.id}: ${p.detail}`);
  };

  it.each([
    ['beside its field', '<span data-box="0 0 40 20">Green</span>' + field('46 0 104 20'), []],
    ['above its field', '<span data-box="0 0 40 20">Green</span>' + field('0 22 58 42'), []],
    [
      'under its field',
      '<span data-box="0 0 40 20">Green</span>' + field('20 0 78 20'),
      ['"Green": under f'],
    ],
    [
      'cut by its own box',
      '<div data-tt-id="b" data-box="0 0 14 20" style="overflow-x: hidden"><i data-box="0 0 40 20">Green</i></div>',
      ['"Green": by b'],
    ],
    // A button's and a list's words are the control's own.
    ['in a control', '<button data-tt-id="b" data-box="0 0 40 20">Go</button>', []],
    [
      'folded away',
      '<details><summary data-box="0 100 40 120">More</summary><span data-box="0 0 40 20">Green</span></details>' +
        field('20 0 78 20'),
      [],
    ],
  ])('a label %s', (_where, html, expected) => {
    expect(cut(html)).toEqual(expected);
  });

  it.each([
    ['beside it', '20 0 90 14', []],
    ['on the next line', '0 16 70 30', ['t: its words do not stand beside it']],
    ['before it', '-60 0 -2 14', ['t: its words do not stand beside it']],
  ])("a box to tick, its words %s, another's before it", (_where, box, expected) => {
    document.body.innerHTML = `<div id="d"><label><span data-box="-80 0 -4 14">Other</span></label>
      <label><input type="checkbox" data-tt-id="t" data-box="0 0 13 13"><span data-box="${box}">Draw Behind</span></label></div>`;
    const root = document.getElementById('d');
    if (!root) throw new Error('no page');
    expect(partedTicks(root).map((p) => `${p.id}: ${p.detail}`)).toEqual(expected);
  });
});

describe("the main window's view (rulings G-69 item 4, G-70 item 4)", () => {
  it.each([
    ['as asked', { width: 1280, height: 640 }, []],
    // The Windows runner, run 52875910717: wider than asked, as high as the rows need.
    ['wider, as high', { width: 1536, height: 640 }, []],
    // The macOS runner's view before the height is asked again with the difference.
    ['lower', { width: 1280, height: 608 }, ['main: 1280 x 608, not 640 high']],
  ])('%s', (_case, given, expected) => {
    expect(mainViewProblems(given, 640).map((p) => `${p.id}: ${p.detail}`)).toEqual(expected);
  });
});
