// The view's fallback to the final renderer's picture (M7 C7.2b; design note M7-design-effects-window.md §7.4): both
// edges of both causes, what is shown meanwhile, and that a picture is never shown for what it is not.

import { describe, expect, it } from 'vitest';
import {
  decodeEffectPicture,
  EffectFallback,
  pictureKey,
  REST_MS,
  type EffectPicture,
  type FallbackTick,
} from './effectFallback';
import { drawFrame, type LayerOps } from './layers';
import type { Affine } from './geometry';
import { planScopes } from './scopes';
import type { Scene } from './scene';
import type { SceneDraw } from './sceneDraws';
import { deviceToPicture } from './webgl2Picture';

const ID: Affine = [1, 0, 0, 1, 0, 0];
const picture = (rev: number): EffectPicture => ({
  generation: 1n,
  documentRev: BigInt(rev),
  frame: 1,
  width: 2,
  height: 1,
  rgba: new Uint8Array(8),
});
const tick = (o: Partial<FallbackTick> = {}): FallbackTick => ({
  key: 'a',
  size: '100x100',
  verdict: 'fits',
  limit: null,
  software: false,
  busy: null,
  toDevice: ID,
  now: 0,
  ...o,
});

/** A fallback whose requests the test answers. */
function bench() {
  const asks: { ok: (p: EffectPicture) => void; no: (e: unknown) => void }[] = [];
  const f = new EffectFallback(
    () =>
      new Promise((ok, no) => {
        asks.push({ ok, no });
      }),
    (e) => (e === 'stale' ? null : String(e)),
  );
  const settle = async () => {
    await Promise.resolve();
    await Promise.resolve();
  };
  const answer = async (i: number, rev: number) => {
    asks[i]?.ok(picture(rev));
    await settle();
  };
  const refuse = async (i: number, why: string) => {
    asks[i]?.no(why);
    await settle();
  };
  return { f, asks, answer, refuse };
}

describe('memory', () => {
  it('starts with the first answer whose need does not fit and ends with the first that does', async () => {
    const { f, asks, answer } = bench();
    expect(f.frame(tick()).mode).toBe('tree');
    const first = f.frame(tick({ verdict: 'refused' }));
    // Nothing made yet: the scene without its effects, and it says so.
    expect(first.mode).toBe('plain');
    expect(first.label).toBe(
      'The final render of the effects is being made: they need more memory than this view may use.',
    );
    await answer(0, 7);
    const shown = f.frame(tick({ verdict: 'refused' }));
    expect(shown.mode).toBe('picture');
    expect(shown.picture?.documentRev).toBe(7n);
    expect(shown.label).toBe(
      'Effects shown from the final render: they need more memory than this view may use.',
    );
    // The same scene and size: the same verdict, no further request.
    f.frame(tick({ verdict: 'refused', now: 5000 }));
    expect(asks.length).toBe(1);
    const after = f.frame(tick({ key: 'b' }));
    expect(after).toEqual({ mode: 'tree', picture: null, pictureToDevice: null, label: null });
  });

  it('the bound is the plan’s bytes at this size: one less does not fit', () => {
    const blur: SceneDraw[] = [
      { kind: 'blur', effectId: 'x', radius: 4, angle: null, draws: [] } as unknown as SceneDraw,
    ];
    const at = (w: number) => planScopes(blur, ID, w, 100, 20).bytes;
    expect(at(100)).toBeGreaterThan(0);
    expect(at(400)).toBeGreaterThan(at(100));
    expect(at(100)).toBe(at(100));
  });
});

describe('speed', () => {
  const slow = { software: true };
  it('three slow redraws in a row in a software context, not two and not with a fast one between', () => {
    const { f } = bench();
    const t = tick(slow);
    f.frame(t);
    expect(f.timed(t)).toBe(true);
    f.redrawn(101, t.size, true);
    f.redrawn(101, t.size, true);
    expect(f.frame(t).label).toBeNull();
    f.redrawn(100, t.size, true);
    f.redrawn(101, t.size, true);
    f.redrawn(101, t.size, true);
    expect(f.frame(t).label).toBeNull();
    f.redrawn(101, t.size, true);
    const s = f.frame(t);
    // Its own last draw still is this scene: it stays until the picture is here.
    expect(s.mode).toBe('tree');
    expect(s.label).toContain('this display draws them too slowly');
    expect(f.frame(tick({ ...slow, key: 'b' })).mode).toBe('plain');
    expect(f.timed(t)).toBe(false);
  });

  it('a graphics device is never judged', () => {
    const { f } = bench();
    const t = tick();
    f.frame(t);
    expect(f.timed(t)).toBe(false);
    for (let i = 0; i < 10; i++) f.redrawn(500, t.size, false);
    expect(f.frame(t).mode).toBe('tree');
  });

  it('ends without a scope or at another size, counts from zero, and not for a fast frame', async () => {
    const { f, answer } = bench();
    const t = tick(slow);
    const fall = () => {
      for (let i = 0; i < 3; i++) f.redrawn(200, t.size, true);
    };
    f.frame(t);
    fall();
    f.frame(t);
    await answer(0, 1);
    f.redrawn(1, t.size, true);
    expect(f.frame(tick({ ...slow, key: 'b' })).mode).toBe('picture');
    expect(f.frame(tick({ ...slow, key: 'c', size: '50x50' })).mode).toBe('tree');
    f.redrawn(200, '50x50', true);
    f.redrawn(200, '50x50', true);
    expect(f.frame(tick({ ...slow, key: 'c', size: '50x50' })).label).toBeNull();
    f.redrawn(200, '50x50', true);
    expect(f.frame(tick({ ...slow, key: 'd', size: '50x50' })).label).not.toBeNull();
    expect(f.frame(tick({ ...slow, key: 'e', size: '50x50', verdict: 'none' })).label).toBeNull();
    expect(f.frame(tick({ ...slow, key: 'f', size: '50x50' })).label).toBeNull();
  });
});

describe('what is shown meanwhile', () => {
  const no = { verdict: 'refused' as const };
  it('asks for nothing during a drag or playback, and says the picture is not updated', async () => {
    const { f, asks, answer } = bench();
    f.frame(tick({ ...no, busy: 'drag' }));
    expect(asks.length).toBe(0);
    expect(f.frame(tick({ ...no, busy: 'drag' })).label).toContain('not made while you drag');
    f.frame(tick(no));
    await answer(0, 1);
    const drag = f.frame(tick({ ...no, key: 'b', busy: 'drag' }));
    expect(drag.mode).toBe('picture');
    expect(drag.label).toContain('not updated while you drag');
    const play = f.frame(tick({ ...no, key: 'c', busy: 'play' }));
    expect(play.label).toContain('not updated while it plays');
    expect(asks.length).toBe(1);
    expect(f.frame(tick({ ...no, key: 'c' })).label).toContain(', updating:');
    expect(asks.length).toBe(2);
  });

  it('a value held by a slider: the newest picture is asked for, and the label says updating until it is of that value (G-47 item 4)', async () => {
    const { f, asks, answer } = bench();
    const at = (key: string, now: number, behind = false) => f.frame(tick({ ...no, key, now, behind }));
    at('r10', 0);
    await answer(0, 1);
    expect(at('r10', 10).label).not.toContain('updating');
    // Held at 20: the scene shown still is the one before, then the one of 20, then its picture.
    expect(at('r10', 20, true).label).toContain(', updating:');
    expect(at('r20', 30).label).toContain(', updating:');
    expect(asks.length).toBe(2);
    // It moves on: the picture of 20 is shown when it comes, still as one that is updating, and the one of 40 is asked for.
    expect(at('r40', 40, true).label).toContain(', updating:');
    await answer(1, 2);
    const between = at('r40', 50);
    expect([between.picture?.documentRev, between.label?.includes(', updating:')]).toEqual([2n, true]);
    expect(asks.length).toBe(3);
    await answer(2, 3);
    const rest = at('r40', 60);
    expect([rest.picture?.documentRev, rest.label]).toEqual([
      3n,
      'Effects shown from the final render: they need more memory than this view may use.',
    ]);
    expect(rest.label).not.toContain('not updated');
  });

  it('a newer request replaces one under way once the view rests; the older answer is dropped', async () => {
    const { f, asks, answer } = bench();
    f.frame(tick({ ...no, now: 0 }));
    f.frame(tick({ ...no, key: 'b', now: 10 }));
    f.frame(tick({ ...no, key: 'b', now: 10 + REST_MS - 1 }));
    expect(asks.length).toBe(1);
    f.frame(tick({ ...no, key: 'b', now: 10 + REST_MS }));
    expect(asks.length).toBe(2);
    await answer(0, 1);
    expect(f.frame(tick({ ...no, key: 'b', now: 200 })).mode).toBe('plain');
    await answer(1, 2);
    expect(f.frame(tick({ ...no, key: 'b', now: 201 })).picture?.documentRev).toBe(2n);
  });

  it('a refusal leaves the effects out with its line, until the view changes', async () => {
    const { f, asks, refuse } = bench();
    f.frame(tick(no));
    await refuse(0, 'the picture is too large');
    const s = f.frame(tick(no));
    expect([s.mode, s.label]).toEqual(['plain', 'Effects not shown: the picture is too large']);
    f.frame(tick(no));
    expect(asks.length).toBe(1);
    f.frame(tick({ ...no, key: 'b' }));
    expect(asks.length).toBe(2);
  });

  it('asks again after an answer that another request ended', async () => {
    const { f, asks, refuse } = bench();
    f.frame(tick(no));
    await refuse(0, 'stale');
    f.frame(tick(no));
    expect(asks.length).toBe(2);
  });

  it('another scene keeps no picture, and an answer on its way for the old one is dropped', async () => {
    const { f, asks, answer } = bench();
    f.frame(tick(no));
    await answer(0, 1);
    expect(f.frame(tick(no)).mode).toBe('picture');
    f.frame(tick({ ...no, key: 'b' }));
    f.forget();
    await answer(1, 1);
    expect(f.frame(tick({ ...no, key: 'c' })).mode).toBe('plain');
    expect(asks.length).toBe(3);
  });

  it('a tree the kernel could not give is named', () => {
    const { f } = bench();
    expect(f.frame(tick({ verdict: 'none', limit: 'effectNesting' }))).toMatchObject({
      mode: 'plain',
      label: 'Effects not shown: they are nested too deep.',
    });
  });
});

describe('the picture itself', () => {
  const bytes = (over: (v: DataView) => void = () => undefined, pixels = 8) => {
    const b = new ArrayBuffer(40 + pixels);
    const v = new DataView(b);
    v.setUint32(0, 0x54545058, false);
    v.setUint32(4, 1, true);
    v.setBigUint64(8, 3n, true);
    v.setBigUint64(16, 2n ** 60n, true);
    v.setUint32(24, 12, true);
    v.setUint32(28, 2, true);
    v.setUint32(32, 1, true);
    over(v);
    return b;
  };
  it('is decoded exactly, and refused by name', () => {
    const p = decodeEffectPicture(bytes());
    expect([p.generation, p.documentRev, p.frame, p.width, p.height, p.rgba.length]).toEqual([
      3n,
      2n ** 60n,
      12,
      2,
      1,
      8,
    ]);
    expect(() => decodeEffectPicture(new ArrayBuffer(39))).toThrow('magic');
    expect(() =>
      decodeEffectPicture(
        bytes((v) => {
          v.setUint8(0, 0);
        }),
      ),
    ).toThrow('magic');
    expect(() =>
      decodeEffectPicture(
        bytes((v) => {
          v.setUint32(4, 2, true);
        }),
      ),
    ).toThrow('version');
    expect(() => decodeEffectPicture(bytes(undefined, 7))).toThrow('size');
    expect(() =>
      decodeEffectPicture(
        bytes((v) => {
          v.setUint32(28, 0, true);
        }, 0),
      ),
    ).toThrow('size');
  });

  it('lies where the view has moved to', () => {
    expect(deviceToPicture([2, 0, 0, 2, 10, 20], [2, 0, 0, 2, 10, 20])).toEqual([1, 0, 0, 1, 0, 0]);
    // Panned by (30, 0): the device pixel (30, 0) shows the picture's (0, 0).
    expect(deviceToPicture([2, 0, 0, 2, 40, 20], [2, 0, 0, 2, 10, 20])).toEqual([1, 0, 0, 1, -30, 0]);
    expect(deviceToPicture([0, 0, 0, 0, 0, 0], ID)).toBeNull();
  });

  it('stands in place of the tree, under the selection’s outlines and the grid over it', () => {
    const calls: string[] = [];
    const push = (s: string) => () => {
      calls.push(s);
    };
    const ops: LayerOps = {
      background: push('background'),
      grid: push('grid'),
      drawing: (e) => {
        calls.push(e.outline ? 'outline' : `draw ${e.drawingId}`);
      },
      begin: push('begin'),
      end: push('end'),
      particles: push('particles'),
      picture: push('picture'),
      endStatic: push('static'),
      overlay: push('overlay'),
    };
    const entry = (id: string, o: object) => ({ drawingId: id, role: 'staticUnder', ...o });
    const scene = {
      viewType: 'camera',
      background: [0, 0, 0, 255],
      grid: { visible: true, type: 'normal', overlay: true },
      overlays: null,
      draws: [{ kind: 'entry', entry: 0, colour: null, copy: [] }],
      entries: [entry('D1', {}), entry('D2', { effectOnly: true }), entry('D3', { outline: 'selection' })],
    } as unknown as Scene;
    drawFrame(scene, ops, () => true, true, 'picture');
    expect(calls).toEqual(['background', 'picture', 'outline', 'grid', 'static', 'overlay']);
    calls.length = 0;
    drawFrame(scene, ops, () => true, true, 'plain');
    expect(calls).toEqual(['background', 'draw D1', 'outline', 'grid', 'static', 'overlay']);
  });
});

describe('what a picture is of (pictureKey)', () => {
  it('two openings at one revision are two pictures; the overlays and the selection are not in it (G-47 item 1)', () => {
    const scene = (o: object) =>
      ({
        opening: 1n,
        documentRev: 7n,
        frame: 3,
        draws: [],
        entries: [],
        selection: null,
        ...o,
      }) as unknown as Scene;
    const key = pictureKey(scene({}));
    expect(pictureKey(scene({}))).toBe(key);
    expect(pictureKey(scene({ selection: { ids: ['a'] } }))).toBe(key);
    expect(pictureKey(scene({ opening: 2n }))).not.toBe(key);
    expect(pictureKey(scene({ documentRev: 8n }))).not.toBe(key);
  });
});
