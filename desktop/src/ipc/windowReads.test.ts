// @vitest-environment node
// M6 C6.2b (design note 10 §2): the animation window's three kernel reads go to their host commands with the generation
// the window follows, and answer the host's value decoded.
import { describe, expect, it } from 'vitest';

import { createEngineApi } from './engine';
import type { HostTransport } from './transport';

describe("the animation window's reads", () => {
  it('each read names the generation and decodes the answer', async () => {
    const sent: { command: string; request: Record<string, unknown> }[] = [];
    const t: HostTransport = {
      kind: 'mock',
      invoke: (command, args) => {
        sent.push({
          command,
          request: JSON.parse((args as { json: string }).json) as Record<string, unknown>,
        });
        return Promise.resolve(JSON.stringify({ read: command }));
      },
      listen: () => Promise.resolve(() => undefined),
    };
    const engine = createEngineApi(t);
    engine.setGeneration(3);
    expect(await engine.functionPlot?.({ width: 200, height: 100 })).toEqual({ read: 'function_plot' });
    expect(await engine.scenePathPreview?.({ view: 'topView', grabId: 1, x: 2, y: 3 })).toEqual({
      read: 'scene_path_preview',
    });
    expect(await engine.recordDots?.({ samples: [] })).toEqual({ read: 'record_dots' });
    expect(await engine.motionPoints?.({})).toEqual({ read: 'motion_points' });
    expect(await engine.effectPage?.({ effectId: 'el_1', frame: 4 })).toEqual({ read: 'effect_page' });
    expect(sent.map((s) => [s.command, s.request['generation']])).toEqual([
      ['function_plot', 3],
      ['scene_path_preview', 3],
      ['record_dots', 3],
      ['motion_points', 3],
      ['effect_page', 3],
    ]);
    expect(sent[0]?.request['width']).toBe(200);
  });

  it("the Edit Texture tool's press and preview name the generation (M7 design note 3 §6)", async () => {
    const sent: { command: string; request: Record<string, unknown> }[] = [];
    const t: HostTransport = {
      kind: 'mock',
      invoke: (command, args) => {
        sent.push({
          command,
          request: JSON.parse((args as { json: string }).json) as Record<string, unknown>,
        });
        return Promise.resolve(JSON.stringify({ read: command }));
      },
      listen: () => Promise.resolve(() => undefined),
    };
    const engine = createEngineApi(t);
    engine.setGeneration(5);
    expect(await engine.fillPress?.({ view: 'drawingView', x: 1, y: 2 })).toEqual({ read: 'fill_press' });
    expect(await engine.fillPreview?.({ grabId: 4, x: 3, y: 4 })).toEqual({ read: 'fill_preview' });
    expect(sent.map((s) => [s.command, s.request['generation']])).toEqual([
      ['fill_press', 5],
      ['fill_preview', 5],
    ]);
    expect(sent[1]?.request['grabId']).toBe(4);
  });
});
