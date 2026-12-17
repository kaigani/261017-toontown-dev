// Reads answered out of order (CI run 45035198984): a surface keeps only its newest read's answers.
import { describe, expect, it } from 'vitest';

import { createHostApi } from '../ipc';
import { createScriptedHost } from '../test-support/scriptedHost';
import { projectLeft, readGate, readQueue } from './readGate';

describe('the read gate', () => {
  it("applies the newest read's answers and drops an older read's", () => {
    const gate = readGate();
    const first = gate();
    expect(first()).toBe(true);
    const second = gate();
    expect(first()).toBe(false);
    expect(second()).toBe(true);
  });

  it('keeps each surface apart', () => {
    const a = readGate();
    const b = readGate();
    const readA = a();
    b();
    expect(readA()).toBe(true);
  });
});

describe('a project left (ruling G-51 item 2; docs/canvas-format.md §24.8)', () => {
  it("ends the tickets of the project before it, and keeps those of what is no project's", () => {
    const gate = readGate();
    const presets = readGate('window');
    const [old, kept] = [gate(), presets()];
    projectLeft();
    expect([old(), kept()]).toEqual([false, true]);
    expect(gate()()).toBe(true);
  });

  it('a read of the new project starts without waiting for the old one, and the old one ending disturbs nothing', async () => {
    const settle = async () => {
      for (let i = 0; i < 6; i++) await Promise.resolve();
    };
    const gate = readGate();
    const queue = readQueue();
    const started: string[] = [];
    const shown: string[] = [];
    const answers: (() => void)[] = [];
    const read = (name: string) => () => {
      const live = gate();
      started.push(name);
      return new Promise<void>((r) => answers.push(r)).then(() => {
        if (live()) shown.push(name);
      });
    };
    queue(read('old'));
    queue(read('old, waiting'));
    projectLeft();
    queue(read('new'));
    expect(started).toEqual(['old', 'new']);
    queue(read('new, waiting'));
    // The old answer arrives after the notice: not shown, and the new project's one read in flight stays the one.
    answers[0]?.();
    await settle();
    expect([started, shown]).toEqual([['old', 'new'], []]);
    answers[1]?.();
    await settle();
    expect([started, shown]).toEqual([['old', 'new', 'new, waiting'], ['new']]);
  });

  it('the notice counts before any surface hears it, once for all of them, opened or closed', async () => {
    for (const name of ['project.opened', 'project.closed']) {
      const h = createScriptedHost();
      const { engine } = createHostApi(h);
      const gate = readGate();
      const old = gate();
      let again = (): boolean => false;
      const heard: boolean[] = [];
      // The first surface reads again at the notice; the second one's hearing does not end that read.
      await engine.onEvent(() => {
        heard.push(old());
        again = gate();
      });
      await engine.onEvent(() => {
        heard.push(again());
      });
      h.event('doc.changed', {});
      expect(heard).toEqual([true, true]);
      const held = again;
      h.event(name, {});
      expect(held()).toBe(false);
      expect(heard.slice(2)).toEqual([false, true]);
    }
  });
});
