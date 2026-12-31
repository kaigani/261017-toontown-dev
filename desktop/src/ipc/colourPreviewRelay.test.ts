// @vitest-environment node
// M7 C7.1b (design note 3 §2, §4.2): the colour editor's preview relay. `colourPreview` sends the pending value to the
// host's `colour_preview` (no generation: it reads nothing of the kernel), and `onColourPreview` hands each relayed
// message to the window; a malformed message is dropped, so the committed value stays drawn.
import { describe, expect, it } from 'vitest';

import type { ColourPreview } from './engine';
import { createEngineApi } from './engine';
import type { HostTransport } from './transport';

describe('the colour preview relay', () => {
  it('sends the pending value and hands every well-formed message to the window', async () => {
    const sent: { command: string; request: Record<string, unknown> }[] = [];
    let deliver: (payload: unknown) => void = () => undefined;
    const t: HostTransport = {
      kind: 'mock',
      invoke: (command, args) => {
        sent.push({
          command,
          request: JSON.parse((args as { json: string }).json) as Record<string, unknown>,
        });
        return Promise.resolve('{}');
      },
      listen: (event, handler) => {
        if (event === 'colour-preview') deliver = handler;
        return Promise.resolve(() => undefined);
      },
    };
    const engine = createEngineApi(t);
    const value = { kind: 'solid', rgba: '#112233FF' };
    await engine.colourPreview?.({ colourId: 'c1', styleId: 's1', value });
    expect(sent).toEqual([{ command: 'colour_preview', request: { colourId: 'c1', styleId: 's1', value } }]);

    const got: ColourPreview[] = [];
    await engine.onColourPreview?.((p) => got.push(p));
    deliver(JSON.stringify({ colourId: 'c1', styleId: 's1', value }));
    deliver(JSON.stringify({ colourId: 'c1', styleId: 's1', value: null }));
    // Malformed: dropped.
    for (const bad of [
      { colourId: 1, styleId: 's1', value: null },
      { colourId: 'c1', value: null },
      { colourId: 'c1', styleId: 's1', value: 3 },
      { colourId: 'c1', styleId: 's1', value: [1] },
      'not json',
    ]) {
      deliver(typeof bad === 'string' ? bad : JSON.stringify(bad));
    }
    expect(got).toEqual([
      { colourId: 'c1', styleId: 's1', value },
      { colourId: 'c1', styleId: 's1', value: null },
    ]);
  });
});
