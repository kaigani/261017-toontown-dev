// A slider's thumb reaches both ends of its track (M7 C7.2b, ruling G-47 item 12): a text field's padding inside a range
// control would stop it short, and 1 of 1 would not look like the most. Judged by the stylesheet itself, as computed.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

import { afterEach, describe, expect, it } from 'vitest';

const styles = readFileSync(resolve('src/styles.css'), 'utf8');

afterEach(() => {
  document.head.replaceChildren();
  document.body.replaceChildren();
});

describe("a slider's ends (G-47 item 12)", () => {
  for (const around of ['', 'properties-panel', 'effect-row', 'tint-field'])
    it(`no padding inside a range control${around ? ` in .${around}` : ''}; a text field keeps its own`, () => {
      const sheet = document.createElement('style');
      sheet.textContent = styles;
      document.head.append(sheet);
      const box = document.createElement('div');
      box.className = around;
      const of = (type: string) => {
        const input = document.createElement('input');
        input.type = type;
        box.append(input);
        return input;
      };
      const range = of('range');
      const text = of('text');
      document.body.append(box);
      expect(getComputedStyle(text).paddingLeft).toBe('8px');
      expect(getComputedStyle(range).paddingLeft).toBe('0px');
      expect(getComputedStyle(range).paddingRight).toBe('0px');
    });
});
