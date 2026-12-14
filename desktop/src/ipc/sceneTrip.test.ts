// @vitest-environment node
// Ruling F-75 (design note 4 §8.5): the window's own commit, undo and redo ask for the open views' scenes in the same
// trip; the host answers `{envelope, scenes}` for a step, and each view receives its entry. An agent's gesture, a dry run
// and other commands ask for none; an answer without scenes is the envelope as before.
import { describe, expect, it } from 'vitest';

import { createEngineApi, type SceneTripView } from './engine';
import type { HostTransport } from './transport';

const envelope = { status: 'ok', result: {}, changes: [], warnings: [], documentRev: 5 };

/** A transport that records each invoke's parsed request and answers `answer(command, request)`. */
function transport(answer: (command: string, request: Record<string, unknown>) => unknown) {
  const sent: { command: string; request: Record<string, unknown> }[] = [];
  const t: HostTransport = {
    kind: 'mock',
    invoke: (command, args) => {
      const request = JSON.parse((args as { json: string }).json) as Record<string, unknown>;
      sent.push({ command, request });
      return Promise.resolve(JSON.stringify(answer(command, request)));
    },
    listen: () => Promise.resolve(() => undefined),
  };
  return { t, sent };
}

/** A view that records what it is given and holds `known`. */
function view(known?: Record<string, unknown>) {
  const got: unknown[] = [];
  const v: SceneTripView = { known: () => known, deliver: (e) => got.push(e) };
  return { v, got };
}

const wrapped = (request: Record<string, unknown>) => ({
  envelope,
  scenes: ((request['scenes'] as { viewId: string }[] | undefined) ?? []).map((s) => ({
    viewId: s.viewId,
    answer: { generation: 0, scene: { viewId: s.viewId } },
  })),
});

describe('the window commit trip (ruling F-75)', () => {
  it('a commit asks for every registered view and hands each its answer', async () => {
    const { t, sent } = transport((_c, r) => wrapped(r));
    const engine = createEngineApi(t);
    const top = view({ paths: { n: '0123456789abcdef' } });
    const cam = view();
    engine.registerSceneView?.('topView', top.v);
    engine.registerSceneView?.('cameraView', cam.v);
    const env = await engine.gestureCommit({ view: 'topView', events: [] });
    expect(env.status).toBe('ok');
    expect(sent[0]?.request['scenes']).toEqual([
      { viewId: 'topView', known: { paths: { n: '0123456789abcdef' } } },
      { viewId: 'cameraView' },
    ]);
    expect(top.got).toMatchObject([
      { answer: { generation: 0, scene: { viewId: 'topView' } }, command: 'gesture_commit' },
    ]);
    expect(cam.got).toMatchObject([
      { answer: { generation: 0, scene: { viewId: 'cameraView' } }, command: 'gesture_commit' },
    ]);
  });

  it('undo and redo ask; another command, a dry run and an agent gesture do not', async () => {
    const { t, sent } = transport((_c, r) => (r['scenes'] ? wrapped(r) : envelope));
    const engine = createEngineApi(t);
    const top = view();
    engine.registerSceneView?.('topView', top.v);
    await engine.run('edit.undo', {}).done;
    await engine.run('edit.redo', {}).done;
    await engine.run('edit.undo', {}, { dryRun: true }).done;
    await engine.run('ui.statusBar.get', {}).done;
    await engine.gestureCommit({ view: 'topView', events: [], agentRequest: 3 });
    expect(sent.map((s) => s.request['scenes'] !== undefined)).toEqual([true, true, false, false, false]);
    expect(top.got.length).toBe(2);
  });

  it('an answer without scenes (no step) is the envelope as before; an unregistered view asks nothing', async () => {
    const { t, sent } = transport(() => envelope);
    const engine = createEngineApi(t);
    const top = view();
    const unregister = engine.registerSceneView?.('topView', top.v);
    expect((await engine.run('edit.undo', {}).done).status).toBe('ok');
    expect(top.got).toEqual([]);
    unregister?.();
    await engine.gestureCommit({ view: 'topView', events: [] });
    expect(sent[1]?.request['scenes']).toBeUndefined();
  });

  it('an error entry is handed to its view (it asks by the notice instead)', async () => {
    const { t } = transport(() => ({
      envelope,
      scenes: [{ viewId: 'topView', error: { code: 'view.notFound' } }],
    }));
    const engine = createEngineApi(t);
    const top = view();
    engine.registerSceneView?.('topView', top.v);
    await engine.gestureCommit({ view: 'topView', events: [] });
    expect(top.got).toMatchObject([{ error: { code: 'view.notFound' }, command: 'gesture_commit' }]);
  });

  it('each view is told when the trip is sent, before its answer (the command-to-frame measurement starts there)', async () => {
    const order: string[] = [];
    const { t } = transport((c, r) => {
      order.push(`invoke ${c}`);
      return r['scenes'] ? wrapped(r) : envelope;
    });
    const engine = createEngineApi(t);
    engine.registerSceneView?.('topView', {
      known: () => undefined,
      sent: (command, sentAt) => order.push(`sent ${command} ${typeof sentAt}`),
      deliver: (e) => order.push(`deliver ${e.command}`),
    });
    await engine.run('edit.undo', {}).done;
    await engine.gestureCommit({ view: 'topView', events: [] });
    await engine.run('edit.undo', {}, { dryRun: true }).done;
    expect(order).toEqual([
      'sent edit.undo number',
      'invoke run_command',
      'deliver edit.undo',
      'sent gesture_commit number',
      'invoke gesture_commit',
      'deliver gesture_commit',
      'invoke run_command',
    ]);
  });
});
