// @vitest-environment node
/// <reference types="node" />
// Form 1.11 (docs/canvas-format.md §24; M7 C7.2b) and 1.12 (§25; C7.3b): the picture with its effects. The kernel's own answers decode to
// their tree (scene.test.ts refuses one corrupt answer per part of R30-R33), and the walk opens, fills and closes each
// scope in the renderer's order (a recording back end).
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import { parseWireJson } from '../ipc/wireJson';
import { apply, compose, type Affine } from './geometry';
import { copyInView, currentUnder, drawFrame, type Drawn, type LayerOps } from './layers';
import { parseSceneAnswer, residentKey, type Matrix, type Scene, type SceneEntry } from './scene';
import { copyMap, drawsOf, MAX_DRAWS, MAX_NESTING, type SceneDraw } from './sceneDraws';

const here = fileURLToPath(new URL('./testdata/scene/', import.meta.url));
const load = (name: string): unknown => parseWireJson(readFileSync(`${here}${name}`, 'utf8'));
const scene = (name: string): Scene => parseSceneAnswer(load(`valid/${name}`)).scene;

/** A tree in one line: `flatten{ clip( ~0 ){ 1 } }`, a copy as `1*2` with the number of its shadows. */
const line = (draws: readonly SceneDraw[]): string =>
  draws
    .map((d) => {
      switch (d.kind) {
        case 'particles':
          return `particles${d.copy.length > 0 ? `*${String(d.copy.length)}` : ''}${d.colour ? '+' : ''}`;
        case 'stand':
          return `here${d.copy.length > 0 ? `*${String(d.copy.length)}` : ''}${d.colour ? '+' : ''}`;
        case 'entry':
          return `${String(d.entry)}${d.copy.length > 0 ? `*${String(d.copy.length)}` : ''}${d.colour ? '+' : ''}`;
        case 'clip':
          return `clip( ${line(d.mask)} ){ ${line(d.draws)} }`;
        default:
          return `${d.kind}{ ${line(d.draws)} }`;
      }
    })
    .join(' ');

describe('form 1.11: the draws', () => {
  it("decodes the kernel's answer with every scope", () => {
    const s = scene('camera-1.11-effects.json');
    expect(line(s.draws ?? [])).toBe(
      'flatten{ blur{ shadowPass{ clip( 0*1 ){ shadowPass{ 1*2 } 1*1 } } } } 2+',
    );
    expect(s.entries.map((e) => e.effectOnly ?? false)).toEqual([true, true, false]);
    expect(s.drawsLimit).toBeNull();
    const angle = scene('camera-1.11-blur-line.json').draws?.[1];
    expect(angle).toMatchObject({ kind: 'blur', radius: 8, angle: 30 });
    expect(line(scene('camera-1.11-skin-shadow.json').draws ?? [])).toBe('shadowPass{ 0*1 } 0');
  });

  it('reads a particle block and its copy in a shadow (form 1.12)', () => {
    const draws = scene('camera-1.12-particles.json').draws ?? [];
    expect(line(draws)).toBe('shadowPass{ particles*1 } particles+');
    const [pass, own] = draws;
    const copy = pass?.kind === 'shadowPass' ? pass.draws[0] : undefined;
    if (own?.kind !== 'particles' || copy?.kind !== 'particles') throw new Error('not the particles');
    expect([copy.effectId, copy.blockId, copy.sprites]).toEqual([own.effectId, own.blockId, own.sprites]);
    expect(copy.stamp).not.toBe(own.stamp);
    expect([copy.background, own.background]).toEqual([
      null,
      [
        [10, 16, 38, 255],
        [58, 78, 122, 255],
      ],
    ]);
  });

  it('reads why there is no tree', () => {
    const s = scene('camera-1.11-limit.json');
    expect([s.draws, s.drawsLimit]).toEqual([null, 'effectNesting']);
  });

  it('takes each bound and refuses one past it', () => {
    const entries = [{ outline: false, role: 'staticUnder' as const }];
    const nested = (n: number): unknown => {
      let d: unknown = { entry: 0 };
      for (let i = 0; i < n; i += 1)
        d = { scope: 'blur', effectId: `b${String(i)}`, radius: i % 2 === 0 ? 0 : 100, draws: [d] };
      return [d];
    };
    expect(drawsOf(nested(MAX_NESTING), true, 11, entries)).toHaveLength(1);
    expect(() => drawsOf(nested(MAX_NESTING + 1), true, 11, entries)).toThrow('nested deeper');
    const many = (n: number) => Array.from({ length: n }, (_, i) => ({ entry: i }));
    const wide = (n: number) =>
      Array.from({ length: n }, () => ({ outline: false, role: 'staticUnder' as const }));
    expect(drawsOf(many(MAX_DRAWS), true, 11, wide(MAX_DRAWS))).toHaveLength(MAX_DRAWS);
    expect(() => drawsOf(many(MAX_DRAWS + 1), true, 11, wide(MAX_DRAWS + 1))).toThrow('more than 65536');
  });
});

/** A recording back end: what it is asked to do, in order. */
function recorder(): { ops: LayerOps; calls: string[]; drawn: { e: SceneEntry; how: Drawn | undefined }[] } {
  const calls: string[] = [];
  const drawn: { e: SceneEntry; how: Drawn | undefined }[] = [];
  const ops: LayerOps = {
    background: () => calls.push('background'),
    grid: (_g, p) => calls.push(`grid ${p}`),
    drawing: (e, how) => {
      drawn.push({ e, how });
      calls.push(`${e.outline ? 'outline' : 'draw'}${how?.mask ? ' mask' : ''}`);
    },
    begin: (s, part) => calls.push(`${s.kind} ${part} {`),
    end: (s, part) => calls.push(`} ${s.kind} ${part}`),
    particles: () => calls.push('particles'),
    picture: () => calls.push('picture'),
    endStatic: () => calls.push('static'),
    overlay: () => calls.push('overlay'),
  };
  return { ops, calls, drawn };
}

describe('the walk of the tree', () => {
  it('opens each scope, draws its mask first, and closes it', () => {
    const s = scene('camera-1.11-effects.json');
    const r = recorder();
    drawFrame(s, r.ops, () => true, true);
    expect(r.calls.filter((c) => !c.startsWith('grid'))).toEqual([
      'background',
      'flatten content {',
      'blur content {',
      'shadowPass content {',
      'clip mask {',
      'draw mask',
      '} clip mask',
      'clip content {',
      'shadowPass content {',
      'draw',
      '} shadowPass content',
      'draw',
      '} clip content',
      '} shadowPass content',
      '} blur content',
      '} flatten content',
      'draw',
      'static',
      'overlay',
    ]);
  });

  it('draws a copy through each shadow in turn, by its own plane', () => {
    const s = scene('camera-1.11-effects.json');
    const r = recorder();
    drawFrame(s, r.ops, () => true, true);
    // Both shadows move by (0.2, -0.2) field; the copy of entry 1 is at 150.588 pixels a field, the mask's at 160.
    const [mask, twice, once, plain] = r.drawn.map((d) => d.how?.copy ?? null);
    const at = (m: Affine | null | undefined) =>
      m ? apply(m, 100, 100).map((v) => Math.round(v * 100) / 100) : null;
    expect(at(mask)).toEqual([132, 132]);
    expect(at(once)).toEqual([130.12, 130.12]);
    expect(at(twice)).toEqual([160.24, 160.24]);
    expect(plain).toBeNull();
    expect(r.drawn[3]?.how?.colour?.mult[3]).toBe(0.5);
  });

  it('composes the copies the innermost first', () => {
    const turn: Affine = [0, 1, -1, 0, 0, 0];
    const move: Affine = [1, 0, 0, 1, 5, 0];
    const plane: Matrix = [2, 0, 0, -2, 10, 10];
    const of = new Map([
      ['in', turn],
      ['out', move],
    ]);
    const copy = [
      { effectId: 'in', plane },
      { effectId: 'out', plane },
    ];
    // (1, 0) in fields is turned to (0, 1), then moved to (5, 1).
    const m = copyMap(copy, of);
    expect(m && apply(compose(m, plane), 1, 0).map((v) => Math.round(v))).toEqual([20, 8]);
  });

  it('leaves out a drawing that has not arrived, and draws the outlines after the tree', () => {
    const s = scene('camera-1.11-effects.json');
    const last = s.entries[2];
    if (!last) throw new Error('no entry');
    const outline: SceneEntry = { ...last, outline: true };
    const r = recorder();
    const missing = residentKey(s.entries[0] ?? last);
    drawFrame({ ...s, entries: [...s.entries, outline] }, r.ops, (k) => k !== missing, true);
    expect(r.calls).not.toContain('draw mask');
    expect(r.calls.slice(-3)).toEqual(['outline', 'static', 'overlay']);
  });

  /** The answer with entry `i` as the current drawing. */
  const withCurrent = (i: number): Scene => {
    const s = scene('camera-1.11-effects.json');
    const entries = s.entries.map((e, k): SceneEntry => ({
      ...e,
      role: k === i ? 'current' : 'staticUnder',
    }));
    return { ...s, entries };
  };

  it('draws held ink after the current drawing wherever the tree has it, as that drawing is drawn (§7.5)', () => {
    const s = withCurrent(1);
    const r = recorder();
    const held: { how: Drawn; after: Drawn | undefined }[] = [];
    drawFrame(
      s,
      r.ops,
      () => true,
      true,
      'tree',
      (how) => {
        r.calls.push('held');
        held.push({ how, after: r.drawn.at(-1)?.how });
      },
    );
    expect(r.calls.filter((c) => !c.startsWith('grid')).slice(7, 14)).toEqual([
      'clip content {',
      'shadowPass content {',
      'draw',
      'held',
      '} shadowPass content',
      'draw',
      'held',
    ]);
    // Each through the copy and the colour of the drawing it lies on.
    expect(held).toHaveLength(2);
    for (const h of held) expect(h.how).toEqual(h.after);
    const toView: Affine = [2, 0, 0, 2, 30, 40];
    const copy = held[1]?.how.copy ?? null;
    const p = copy && apply(copy, 35, 30);
    const seen = copyInView(copy, toView);
    expect(seen && p && apply(seen, 100, 100)).toEqual(p && apply(toView, p[0], p[1]));
  });

  it('holds ink where an empty current drawing stands, through what its first stroke will go through (§24.1)', () => {
    const s = scene('camera-1.11-first-stroke.json');
    expect(line(s.draws ?? [])).toBe('0 clip( 1 ){ shadowPass{ here*1 } here+ }');
    expect(s.entries.some((e) => e.role === 'current')).toBe(false);
    const r = recorder();
    const held: Drawn[] = [];
    drawFrame(
      s,
      r.ops,
      () => true,
      true,
      'tree',
      (how) => {
        r.calls.push('held');
        held.push(how);
      },
    );
    const calls = r.calls.slice(r.calls.indexOf('clip content {'));
    expect(calls.slice(0, calls.indexOf('} clip content') + 1)).toEqual([
      'clip content {',
      'shadowPass content {',
      'held',
      '} shadowPass content',
      'held',
      '} clip content',
    ]);
    const [shade, ink] = held;
    expect([shade?.colour, ink?.copy]).toEqual([null, null]);
    expect(ink?.colour?.mult).toEqual([0.5, 1, 1, 1]);
    expect(shade?.copy?.slice(4).every((v) => Math.abs(v) > 0)).toBe(true);
    expect(currentUnder(s)).toEqual({ under: true, hidden: true });
  });

  it('an empty drawing may be hidden as one with something in it may', () => {
    const s = scene('camera-1.11-first-stroke.json');
    const clip = s.draws?.[1];
    if (clip?.kind !== 'clip') throw new Error('the clip');
    const of = (draws: SceneDraw[]) => currentUnder({ ...s, draws });
    // In a shadow and by itself; only its shadow; alone; as a mask.
    expect(of(clip.draws)).toEqual({ under: true, hidden: false });
    expect(of(clip.draws.slice(0, 1))).toEqual({ under: true, hidden: true });
    expect(of([{ kind: 'stand', copy: [], colour: null }])).toEqual({ under: false, hidden: false });
    expect(of([{ ...clip, mask: [{ kind: 'stand', copy: [], colour: null }], draws: [] }])).toEqual({
      under: true,
      hidden: true,
    });
  });

  it('holds ink on a drawing that has not arrived, and none without the tree', () => {
    const asked = (mode: 'tree' | 'plain' | 'picture') => {
      let n = 0;
      drawFrame(
        withCurrent(1),
        recorder().ops,
        () => false,
        true,
        mode,
        () => n++,
      );
      return n;
    };
    expect([asked('tree'), asked('plain'), asked('picture')]).toEqual([2, 0, 0]);
  });

  it('says whether the current drawing stands under effects and may be hidden', () => {
    // Entry 0 is the clip's mask, 1 is in the clip, 2 has a colour of its own outside every scope.
    expect([0, 1, 2].map((i) => currentUnder(withCurrent(i)))).toEqual([
      { under: true, hidden: true },
      { under: true, hidden: true },
      { under: true, hidden: false },
    ]);
    expect(currentUnder(null)).toEqual({ under: false, hidden: false });
    const s = withCurrent(2);
    const bare = s.draws?.filter((d) => d.kind === 'entry').map((d) => ({ ...d, colour: null })) ?? null;
    expect(currentUnder({ ...s, draws: bare })).toEqual({ under: false, hidden: false });
  });

  it('without a tree an entry that is only an effect’s is not drawn', () => {
    const r = recorder();
    drawFrame(scene('camera-1.11-limit.json'), r.ops, () => true, true);
    expect(r.drawn).toHaveLength(1);
  });
});
