// SI-157: a gesture's commit goes out after the reports before it, and the end of its modal state only once the commit
// has answered; C42B-R2-03: an end is never overtaken by the start before it.
import { describe, expect, it } from 'vitest';

import { gestureOrder, type GestureModal } from './gestureOrder';

/** An engine whose calls are logged and answered only when the test says so. */
function fakeEngine() {
  const log: string[] = [];
  const pending: (() => void)[] = [];
  const later = <T>(what: string, value: T, fail = false) =>
    new Promise<T>((resolve, reject) => {
      log.push(`send ${what}`);
      pending.push(() => {
        log.push(`answer ${what}`);
        if (fail) reject(new Error(what));
        else resolve(value);
      });
    });
  let failCommit = false;
  return {
    log,
    failNextCommit() {
      failCommit = true;
    },
    /** Answers the oldest unanswered call, then lets the promise chain run. */
    async answer() {
      pending.shift()?.();
      for (let i = 0; i < 10; i++) await Promise.resolve();
    },
    engine: {
      report(r: { modal: GestureModal }) {
        return later(r.modal ? `on ${r.modal.title}` : 'end', undefined);
      },
      gestureCommit(request: string) {
        const fail = failCommit;
        failCommit = false;
        return later(`commit ${request}`, `env ${request}`, fail);
      },
    },
  };
}

const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
};

describe('the order of a gesture window messages (SI-157)', () => {
  it('sends the commit after the press report and reports the end only after the commit answered', async () => {
    const f = fakeEngine();
    const o = gestureOrder(f.engine);
    o.report({ kind: 'gesture', title: 'transform' });
    const answered = o.commitThenEnd('drag');
    await settle();
    // The commit waits for the press report's answer.
    expect(f.log).toEqual(['send on transform']);
    await f.answer();
    expect(f.log).toEqual(['send on transform', 'answer on transform', 'send commit drag']);
    // The end is not reported while the commit is unanswered.
    await settle();
    expect(f.log).not.toContain('send end');
    await f.answer();
    expect(f.log).toEqual([
      'send on transform',
      'answer on transform',
      'send commit drag',
      'answer commit drag',
      'send end',
    ]);
    await expect(answered).resolves.toBe('env drag');
  });

  it('reports the end after a commit that failed, and keeps later messages behind it', async () => {
    const f = fakeEngine();
    const o = gestureOrder(f.engine);
    f.failNextCommit();
    const answered = o.commitThenEnd('bad');
    o.report({ kind: 'gesture', title: 'select' });
    await settle();
    await f.answer();
    await expect(answered).rejects.toThrow('commit bad');
    // The press report waits for the end's answer.
    expect(f.log).toEqual(['send commit bad', 'answer commit bad', 'send end']);
    await f.answer();
    expect(f.log).toEqual([
      'send commit bad',
      'answer commit bad',
      'send end',
      'answer end',
      'send on select',
    ]);
  });

  it("a commit still waiting for its press's grab id keeps its place: the next gesture's report waits for it", async () => {
    // M6 C6.1b (design note 2 §7): a scene view's release names the grab its press recorded, answered later.
    const f = fakeEngine();
    const o = gestureOrder(f.engine);
    let grab: (id: string) => void = () => undefined;
    const completed = new Promise<string>((resolve) => {
      grab = resolve;
    });
    const answered = o.commitThenEnd(completed);
    o.report({ kind: 'gesture', title: 'rotate' });
    await settle();
    // Nothing goes out before the commit has its grab id.
    expect(f.log).toEqual([]);
    grab('drag with grab 7');
    await settle();
    expect(f.log).toEqual(['send commit drag with grab 7']);
    await f.answer();
    await expect(answered).resolves.toBe('env drag with grab 7');
    await f.answer();
    expect(f.log).toEqual([
      'send commit drag with grab 7',
      'answer commit drag with grab 7',
      'send end',
      'answer end',
      'send on rotate',
    ]);
  });

  it("F-51: a lost capture's end of the modal state waits for the checked abort's answer", async () => {
    // An agent change waiting on the gesture (user priority) runs only after the end; the end follows the abort's
    // answer, so the comparison is never overtaken.
    const f = fakeEngine();
    const o = gestureOrder(f.engine);
    o.report({ kind: 'gesture', title: 'select' });
    let answerAbort: () => void = () => undefined;
    const abort = new Promise<void>((r) => {
      answerAbort = r;
    });
    o.endAfter(abort);
    await settle();
    await f.answer();
    expect(f.log).toEqual(['send on select', 'answer on select']);
    // The abort has not answered: no end yet.
    await settle();
    expect(f.log).not.toContain('send end');
    answerAbort();
    await settle();
    expect(f.log).toEqual(['send on select', 'answer on select', 'send end']);
  });

  it('F-51: an abort that fails still ends the modal state, and later messages wait for the end', async () => {
    const f = fakeEngine();
    const o = gestureOrder(f.engine);
    o.endAfter(Promise.reject(new Error('abort refused')));
    o.report({ kind: 'gesture', title: 'rotate' });
    await settle();
    expect(f.log).toEqual(['send end']);
    await f.answer();
    expect(f.log).toEqual(['send end', 'answer end', 'send on rotate']);
  });
});
