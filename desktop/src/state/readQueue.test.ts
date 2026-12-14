// @vitest-environment node
// Ruling F-82 item 3 (design note 10 §9a): one read in flight per queue; triggers while it is in flight make one more
// read after it (the newest), never one each.
import { describe, expect, it } from 'vitest';

import { readQueue } from './readGate';

/** A read the test answers by hand, recording each start. */
function reads() {
  const started: number[] = [];
  const answers: (() => void)[] = [];
  const read = (n: number) => () =>
    new Promise<void>((resolve) => {
      started.push(n);
      answers.push(resolve);
    });
  const answer = async () => {
    answers.shift()?.();
    for (let i = 0; i < 4; i++) await Promise.resolve();
  };
  return { started, read, answer, pending: () => answers.length };
}

describe('the read queue (F-82 item 3)', () => {
  it('ten triggers while a read is in flight make one more read, the newest', async () => {
    const r = reads();
    const q = readQueue();
    for (let n = 1; n <= 10; n++) q(r.read(n));
    expect(r.started).toEqual([1]);
    expect(r.pending()).toBe(1);
    await r.answer();
    expect(r.started).toEqual([1, 10]);
    expect(r.pending()).toBe(1);
    await r.answer();
    expect(r.started).toEqual([1, 10]);
    expect(r.pending()).toBe(0);
  });

  it('a refused or throwing read still lets the next one run', async () => {
    const q = readQueue();
    const started: string[] = [];
    q(() => {
      started.push('a');
      return Promise.reject(new Error('refused'));
    });
    q(() => {
      started.push('b');
      throw new Error('thrown');
    });
    for (let i = 0; i < 6; i++) await Promise.resolve();
    expect(started).toEqual(['a', 'b']);
    q(() => {
      started.push('c');
      return Promise.resolve();
    });
    expect(started).toEqual(['a', 'b', 'c']);
  });

  it('queues are independent per component and kind', () => {
    const r = reads();
    const a = readQueue();
    const b = readQueue();
    a(r.read(1));
    b(r.read(2));
    a(r.read(3));
    expect(r.started).toEqual([1, 2]);
  });
});
