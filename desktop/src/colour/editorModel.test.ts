// M7 design note 3 §4.3: the colour editor's arithmetic. Every RGB colour survives HSV and back at the controls'
// precision; typed components are clamped to their ranges; the area's point is exact on every axis; the comparison that
// decides G-5 condition 3 sees the kernel's form, not the spelling.
import { describe, expect, it } from 'vitest';

import {
  areaAxes,
  areaPoint,
  clampTo,
  editValueOf,
  fromHsv,
  parseHex,
  sameValue,
  toHex,
  toHsv,
  wireValue,
  withColour,
  type Axis,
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
