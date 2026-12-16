// M7 design note 3 §4.3: the colour editor's arithmetic. Every RGB colour survives HSV and back at the controls'
// precision; typed components are clamped to their ranges; the area's point is exact on every axis; the comparison that
// decides G-5 condition 3 sees the kernel's form, not the spelling.
import { describe, expect, it } from 'vitest';

import {
  addStop,
  areaAxes,
  areaPoint,
  barPosition,
  clampTo,
  colourAt,
  editValueOf,
  keepIndices,
  MAX_GRADIENT_STOPS,
  moveStop,
  removeStop,
  fromHsv,
  parseHex,
  sameValue,
  toHex,
  toHsv,
  wireValue,
  withColour,
  type Axis,
  type EditValue,
  type Stop,
} from './editorModel';

describe('the colour editor model', () => {
  it('takes every RGB colour through HSV and back unchanged, and spells it as the kernel does', () => {
    let worst = 0;
    for (let r = 0; r < 256; r += 5)
      for (let g = 0; g < 256; g += 3)
        for (let b = 0; b < 256; b += 7) {
          const c = { r, g, b, a: 200 };
          const back = fromHsv(toHsv(c), c.a);
          worst = Math.max(worst, Math.abs(back.r - r), Math.abs(back.g - g), Math.abs(back.b - b));
          expect(back.a).toBe(200);
        }
    expect(worst).toBe(0);
    expect(toHex({ r: 255, g: 10, b: 0, a: 128 })).toBe('#FF0A0080');
    expect(parseHex('#ff0a0080')).toEqual({ r: 255, g: 10, b: 0, a: 128 });
    expect(parseHex('#FF0A00')).toEqual({ r: 255, g: 10, b: 0, a: 255 });
    for (const bad of ['FF0A0080', '#FF0A008', '#GG0A0080', 7, null]) expect(parseHex(bad)).toBeNull();
  });

  it('clamps typed components to their ranges (03 §6.2) and rounds them', () => {
    expect(clampTo('r', 300)).toBe(255);
    expect(clampTo('r', -4)).toBe(0);
    expect(clampTo('h', 360)).toBe(359);
    expect(clampTo('s', 100.4)).toBe(100);
    expect(clampTo('v', 101)).toBe(100);
    expect(clampTo('a', 12.6)).toBe(13);
    expect(clampTo('g', Number.NaN)).toBe(0);
  });

  it("answers the area's point exactly for every axis: the three components are the model's", () => {
    const axes: Axis[] = ['h', 's', 'v', 'r', 'g', 'b'];
    for (const fixed of axes) {
      const [ax, ay] = areaAxes(fixed);
      expect(new Set([fixed, ax, ay]).size).toBe(3);
      const hsvModel = ['h', 's', 'v'].includes(fixed);
      expect([ax, ay].every((a) => ['h', 's', 'v'].includes(a))).toBe(hsvModel);
    }
    // R fixed at 10: the area is B across and G up.
    expect(areaPoint('r', 10, 200, 30, 77).rgba).toEqual({ r: 10, g: 30, b: 200, a: 77 });
    // H fixed at 120: S across and V up; full saturation and value is pure green.
    const p = areaPoint('h', 120, 100, 100, 255);
    expect(p.rgba).toEqual({ r: 0, g: 255, b: 0, a: 255 });
    expect(p.hsv).toEqual({ h: 120, s: 100, v: 100 });
    // A grey keeps the hue the controls hold.
    expect(areaPoint('h', 200, 0, 50, 255).hsv?.h).toBe(200);
    // Out of range is clamped, not wrapped.
    expect(areaPoint('g', 999, -5, 400, 255).rgba).toEqual({ r: 255, g: 255, b: 0, a: 255 });
  });

  it("compares values in the kernel's form: spelling and stop order do not count, a change does", () => {
    const solid = editValueOf({ rgba: '#ff0000ff' });
    expect(sameValue(solid, editValueOf({ rgba: '#FF0000FF' }))).toBe(true);
    expect(sameValue(solid, editValueOf({ rgba: '#FF0000FE' }))).toBe(false);
    const g1 = editValueOf({
      stops: [
        { position: 0, rgba: '#000000FF' },
        { position: 1, rgba: '#FFFFFFFF' },
      ],
    });
    const g2 = editValueOf({
      stops: [
        { position: 1, rgba: '#ffffffff' },
        { position: 0, rgba: '#000000ff' },
      ],
    });
    expect(sameValue(g1, g2)).toBe(true);
    expect(sameValue(g1, solid)).toBe(false);
    expect(sameValue(null, null)).toBe(true);
    expect(sameValue(null, solid)).toBe(false);
    // A texture is not edited here: no value.
    expect(editValueOf({ image: 'img_1', tile: true })).toBeNull();
    expect(editValueOf({ stops: [{ position: 0, rgba: '#000000FF' }] })).toBeNull();
  });

  it('edits the selected stop of a gradient by its stable index, and sends stops in position order', () => {
    const g = editValueOf({
      stops: [
        { position: 0.8, rgba: '#FF0000FF' },
        { position: 0.2, rgba: '#00FF00FF' },
      ],
    });
    if (g?.kind !== 'gradient') throw new Error('a gradient');
    // Index 0 is the stop at 0.8 (its place in the kernel's list), whatever the sorted order.
    const edited = withColour(g, 0, { r: 0, g: 0, b: 255, a: 255 });
    expect(wireValue(edited)).toEqual({
      stops: [
        { position: 0.2, rgba: '#00FF00FF' },
        { position: 0.8, rgba: '#0000FFFF' },
      ],
    });
  });
});

describe('the gradient bar arithmetic (design note 3 §4.3)', () => {
  const K = { r: 0, g: 0, b: 0, a: 255 };
  const W = { r: 255, g: 255, b: 255, a: 255 };
  const grad = (stops: Stop[]): EditValue => ({ kind: 'gradient', stops });
  const two = grad([
    { index: 0, position: 0, rgba: K },
    { index: 1, position: 1, rgba: W },
  ]);

  it('reads the colour at a position as the canvas draws it: linear between neighbours, the ends held', () => {
    const s: Stop[] = [
      { index: 0, position: 0.2, rgba: K },
      { index: 1, position: 0.6, rgba: { r: 200, g: 100, b: 0, a: 55 } },
    ];
    expect(colourAt(s, 0)).toEqual(K);
    // Each stop weighted by its alpha (SI-271): 200 × 27.5 / 155.
    expect(colourAt(s, 0.4)).toEqual({ r: 35, g: 18, b: 0, a: 155 });
    expect(colourAt(s, 1)).toEqual({ r: 200, g: 100, b: 0, a: 55 });
    expect(barPosition(-3)).toBe(0);
    expect(barPosition(0.12345)).toBe(0.123);
    expect(barPosition(Number.NaN)).toBe(0);
  });

  it("adds a stop with a new identity, up to the kernel's bound and not one past it", () => {
    const r = addStop(two, 0.25);
    expect(r?.index).toBe(2);
    expect(r?.value).toEqual(
      grad([
        { index: 0, position: 0, rgba: K },
        { index: 2, position: 0.25, rgba: { r: 64, g: 64, b: 64, a: 255 } },
        { index: 1, position: 1, rgba: W },
      ]),
    );
    const many = (n: number) =>
      grad(Array.from({ length: n }, (_, i) => ({ index: i, position: i / n, rgba: K })));
    expect(addStop(many(MAX_GRADIENT_STOPS - 1), 0.5)?.value).toMatchObject({
      stops: { length: MAX_GRADIENT_STOPS },
    });
    expect(addStop(many(MAX_GRADIENT_STOPS), 0.5)).toBeNull();
    expect(addStop({ kind: 'solid', rgba: K }, 0.5)).toBeNull();
  });

  it('moves a stop clamped and sorted; removes one only while more than two remain', () => {
    expect(moveStop(two, 0, 1.5)).toEqual(
      grad([
        { index: 0, position: 1, rgba: K },
        { index: 1, position: 1, rgba: W },
      ]),
    );
    expect(moveStop(two, 9, 0.5)).toBe(two);
    expect(removeStop(two, 0)).toBeNull();
    const three = addStop(two, 0.5)?.value ?? two;
    expect(removeStop(three, 2)).toEqual(two);
    expect(removeStop(three, 9)).toBeNull();
  });

  it("keeps the editor's stop identities across the kernel's answer of the same value, and only then", () => {
    // The editor added stop 2 at 0.25; the kernel answers the stops numbered in position order.
    const sent = addStop(two, 0.25)?.value ?? two;
    const answered = editValueOf(wireValue(sent));
    expect(answered?.kind === 'gradient' && answered.stops.map((s) => s.index)).toEqual([0, 1, 2]);
    const kept = keepIndices(answered, sent);
    expect(kept?.kind === 'gradient' && kept.stops.map((s) => s.index)).toEqual([0, 2, 1]);
    const other = editValueOf({
      stops: [
        { position: 0, rgba: '#000000FF' },
        { position: 0.3, rgba: '#404040FF' },
        { position: 1, rgba: '#FFFFFFFF' },
      ],
    });
    expect(keepIndices(other, sent)).toBe(other);
  });
});
