// M5 C5.2b, plan §11: the Exposure Sheet window's budgets on the workstation (`c51b-timing-three-way.py --budgets --only
// xsheet`, a diagnostics build). The scene: 1,000 drawing columns, the first exposing frames 1-9,999 and the others 1-60,
// built through commands. The panel's draw probe (ExposureSheetPanel.tsx, diagnostics builds only) records each draw's
// work and what it showed.
//
// - the read of a window of 40 columns by 60 frames (`xsheet.exposures.get`): p95 <= 5 ms in a release build;
// - the work per frame while scrolling down and across: the draw's p95 <= 8 ms, and at most 1 % of the frame intervals
//   over twice the control's median (the same frames with nothing changing, D-33);
// - a click on a cell to the selection drawn, and a wheel step to the repaint: p95 <= two control frames;
// - thumbnails for a screenful of cells: a first batch within 250 ms, the screen within 2 s (a proposal, Q3; E-56);
// - release to commit for a cell drag: p95 <= 50 ms (E-44's limit: on a large scene this misses until M11 C11.1).
//
// Not product code: absent from the default build.
import type { HostApi } from '../ipc';
import { LAYOUT } from '../xsheet/geometry';

type Json = Record<string, unknown>;
interface Draw {
  readonly at: number;
  readonly ms: number;
  readonly scrollTop: number;
  readonly scrollLeft: number;
  readonly cells: string;
  readonly thumbs: number;
}

const frame = () =>
  new Promise<number>((r) => {
    requestAnimationFrame(r);
  });
const sleep = (ms: number) =>
  new Promise<void>((r) => {
    setTimeout(r, ms);
  });

function quantile(values: readonly number[], q: number): number {
  if (values.length === 0) return Number.NaN;
  const s = [...values].sort((a, b) => a - b);
  return s[Math.round((s.length - 1) * q)] ?? Number.NaN;
}
const p95 = (xs: readonly number[]) => quantile(xs, 0.95);

function el(id: string): HTMLElement | null {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  return e instanceof HTMLElement ? e : null;
}

async function intervals(n: number, step: (i: number) => void | Promise<void>): Promise<number[]> {
  const out: number[] = [];
  let last = await frame();
  for (let i = 0; i < n; i++) {
    await step(i);
    const now = await frame();
    out.push(now - last);
    last = now;
  }
  return out;
}

export async function runSheetBudgets(host: HostApi, workDir: string | null): Promise<Json> {
  const engine = host.engine;
  const run = async (command: string, params: Json): Promise<Json> => {
    const env = await engine.run(command, params).done;
    if (env.status !== 'ok')
      throw new Error(`${command}: ${env.error?.code ?? 'error'} ${env.error?.message ?? ''}`);
    return (env.result ?? {}) as Json;
  };
  const draws: Draw[] = [];
  (window as unknown as { __ttSheetDraws?: Draw[] }).__ttSheetDraws = draws;
  // Every command the window sends, counted by name: what each measured phase asked of the engine.
  const sent = new Map<string, number>();
  const originalRun = engine.run.bind(engine);
  (engine as { run: typeof engine.run }).run = (command, params, options) => {
    sent.set(command, (sent.get(command) ?? 0) + 1);
    return originalRun(command, params, options);
  };
  const snapshot = () => new Map(sent);
  const sentSince = (before: ReadonlyMap<string, number>): Json => {
    const out: Json = {};
    for (const [k, v] of sent) if (v - (before.get(k) ?? 0) > 0) out[k] = v - (before.get(k) ?? 0);
    return out;
  };
  const answerMs = async () => {
    const t0 = performance.now();
    await run('playback.state.get', {});
    return performance.now() - t0;
  };
  const quiet = async () => {
    const t0 = performance.now();
    while ((await answerMs()) > 30 && performance.now() - t0 < 120_000) await sleep(50);
    await sleep(200);
  };
  const phases: Json[] = [];
  const phaseEnd = async (name: string, before: ReadonlyMap<string, number>) => {
    phases.push({ name, sent: sentSince(before), backlogMsAfter: await answerMs() });
  };

  if (workDir === null) throw new Error('no folder to save the scene in');
  const path = `${workDir}/tt-sheet-budgets.animpkg`;
  const built = performance.now();
  const reopened = await engine.run('project.open', { path, onUnsaved: 'discard' }).done;
  const reusedJob = reopened.status === 'ok' ? (reopened.result as Json | undefined)?.['jobId'] : undefined;
  const reused =
    typeof reusedJob === 'string' &&
    (await engine.run('job.wait', { jobId: reusedJob, timeoutMs: 600_000 }).done).status === 'ok' &&
    (await engine.run('project.info.get', {}).done).status === 'ok';
  if (!reused) {
    await run('project.create', { name: 'Sheet budgets', onUnsaved: 'discard' });
    // Hidden while the scene is built: a shown sheet reads again after each change.
    await run('window.panel.set', { panelId: 'xsheet', visible: false });
    const ids = (r: Json) => (Array.isArray(r['elementIds']) ? (r['elementIds'] as string[]) : []);
    const made: string[] = [];
    for (let b = 0; b < 11; b++)
      made.push(...ids(await run('element.create', { type: 'drawing', count: b === 10 ? 10 : 99 })));
    for (const [i, id] of made.entries())
      await run('element.drawing.create', {
        elementId: id,
        name: '1',
        exposeFrom: 1,
        exposeTo: i === 0 ? 9999 : 60,
      });
    const saved = await run('project.saveAs', { path, onExists: 'overwrite' });
    if (typeof saved['jobId'] === 'string')
      await run('job.wait', { jobId: saved['jobId'], timeoutMs: 600_000 });
  }
  const buildSeconds = (performance.now() - built) / 1000;
  const sheetAll = await run('xsheet.exposures.get', { from: 1, to: 1 });
  const columns = ((sheetAll['columns'] as Json[] | undefined) ?? [])
    .map((c) => c['elementId'])
    .filter((x): x is string => typeof x === 'string');

  // 1. The read of a window of 40 columns by 60 frames (the kernel's answer as the window receives it).
  await quiet();
  const reads: number[] = [];
  for (let i = 0; i < 60; i++) {
    const from = 1 + (i % 10) * 40;
    const t0 = performance.now();
    await run('xsheet.exposures.get', { elementIds: columns.slice(from, from + 40), from: 1, to: 60 });
    reads.push(performance.now() - t0);
  }

  await run('window.panel.set', { panelId: 'xsheet', visible: true, focus: true });
  // The sheet shows once its first read (1,000 columns) is drawn: its grid reports the revision (bounded at 60 s).
  for (let i = 0; i < 1200 && !(el('xsheet.grid')?.dataset['ttValue'] ?? ''); i++) await sleep(50);
  await sleep(500);
  const box = el('xsheet');
  const grid = el('xsheet.grid');
  if (!box || !grid) {
    const shown = [...document.querySelectorAll('[data-tt-id^="xsheet"]')]
      .slice(0, 8)
      .map((e) => e.getAttribute('data-tt-id'));
    throw new Error(`the Exposure Sheet is not shown (shown: ${JSON.stringify(shown)})`);
  }

  const control = await intervals(120, () => undefined);
  const controlMedian = quantile(control, 0.5);
  const work = (from: number) => draws.filter((d) => d.at >= from).map((d) => d.ms);
  const over = (xs: readonly number[]) =>
    xs.filter((x) => x > 2 * controlMedian).length / Math.max(1, xs.length);
  const wheel = (dx: number, dy: number) => {
    box.dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaX: dx, deltaY: dy }));
  };

  // 2. Scrolling down one row a frame, then across one column a frame.
  await quiet();
  let mark = snapshot();
  let since = performance.now();
  const downIntervals = await intervals(120, () => {
    wheel(0, LAYOUT.rowHeight);
  });
  const downWork = work(since);
  await phaseEnd('scrolling down', mark);
  await quiet();
  mark = snapshot();
  since = performance.now();
  const acrossIntervals = await intervals(120, () => {
    wheel(LAYOUT.columnWidth, 0);
  });
  const acrossWork = work(since);
  await phaseEnd('scrolling across', mark);

  // Back to the top left for the clicks.
  for (let i = 0; i < 400; i++) wheel(-100_000, -100_000);
  await sleep(300);

  // 3. A click on a cell to the selection drawn (30 samples, alternating frames in the first column).
  await quiet();
  mark = snapshot();
  const fire = (type: string, x: number, y: number, buttons: number) => {
    const r = grid.getBoundingClientRect();
    grid.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        clientX: r.left + x,
        clientY: r.top + y,
        button: 0,
        buttons,
        pointerId: 43,
        pointerType: 'mouse',
        isPrimary: true,
      }),
    );
  };
  const clicks: number[] = [];
  for (let i = 0; i < 30; i++) {
    const f = 3 + (i % 2) * 4;
    const y = (f - 1) * LAYOUT.rowHeight + LAYOUT.rowHeight / 2;
    const want = `:${String(f)}-${String(f)}`;
    const t0 = performance.now();
    fire('pointerdown', 20, y, 1);
    fire('pointerup', 20, y, 0);
    for (let k = 0; k < 120; k++) {
      const hit = draws.find((d) => d.at >= t0 && d.cells.endsWith(want));
      if (hit) {
        clicks.push(hit.at + hit.ms - t0);
        break;
      }
      await frame();
    }
    await sleep(100);
  }
  await phaseEnd('clicks', mark);

  // 4. A wheel step to the scrolled repaint (30 samples).
  wheel(0, 30 * LAYOUT.rowHeight);
  await quiet();
  mark = snapshot();
  const wheels: number[] = [];
  for (let i = 0; i < 30; i++) {
    const before = draws[draws.length - 1]?.scrollTop ?? 0;
    const t0 = performance.now();
    wheel(0, i % 2 === 0 ? 66 : -66);
    for (let k = 0; k < 120; k++) {
      const hit = draws.find((d) => d.at >= t0 && d.scrollTop !== before);
      if (hit) {
        wheels.push(hit.at + hit.ms - t0);
        break;
      }
      await frame();
    }
    await sleep(100);
  }
  await phaseEnd('wheel steps', mark);

  // 5. Thumbnails for a screenful of cells: the option on, the first thumbnail drawn and the screen's all drawn.
  for (let i = 0; i < 400; i++) wheel(-100_000, -100_000);
  await quiet();
  mark = snapshot();
  const t5 = performance.now();
  await run('xsheet.display.set', { thumbnails: true });
  let firstBatch = Number.NaN;
  let screen = Number.NaN;
  for (let k = 0; k < 600; k++) {
    const last = draws[draws.length - 1];
    if (Number.isNaN(firstBatch) && last && last.at >= t5 && last.thumbs > 0)
      firstBatch = last.at + last.ms - t5;
    if (!el('xsheet.thumbnailsProgress') && last && last.at >= t5 && last.thumbs > 0) {
      screen = last.at + last.ms - t5;
      break;
    }
    await frame();
  }
  await run('xsheet.display.set', { thumbnails: false });
  await phaseEnd('thumbnails', mark);

  // 6. Release to commit for a cell drag: frames 2-3 of the second column moved down, then undone (10 samples).
  await quiet();
  mark = snapshot();
  const commits: number[] = [];
  const original = engine.timingGesture.bind(engine);
  let releaseAt = 0;
  (engine as { timingGesture: typeof engine.timingGesture }).timingGesture = async (request) => {
    if (request.phase === 'release') releaseAt = performance.now();
    const answer = await original(request);
    if (request.phase === 'release') commits.push(performance.now() - releaseAt);
    return answer;
  };
  const second = columns[1] ?? '';
  const x = LAYOUT.columnWidth + 20;
  for (let i = 0; i < 10; i++) {
    await run('cell.select', { elementIds: [second], from: 2, to: 3 });
    await sleep(150);
    fire('pointerdown', x, 1.5 * LAYOUT.rowHeight, 1);
    await frame();
    fire('pointermove', x, 4.5 * LAYOUT.rowHeight, 1);
    await frame();
    fire('pointermove', x, 8.5 * LAYOUT.rowHeight, 1);
    await frame();
    fire('pointerup', x, 8.5 * LAYOUT.rowHeight, 0);
    for (let k = 0; k < 200 && commits.length <= i; k++) await frame();
    // Undone when it committed (a drag that committed nothing leaves nothing to undo; the row counts the commits).
    await engine.run('edit.undo', {}).done.catch(() => undefined);
  }
  (engine as { timingGesture: typeof engine.timingGesture }).timingGesture = original;
  await phaseEnd('cell drag', mark);

  const rows: Json[] = [
    {
      name: 'the read of 40 columns by 60 frames',
      p95Ms: p95(reads),
      samples: reads.length,
      ok: p95(reads) <= 5,
    },
    {
      name: 'work per frame while scrolling down',
      drawP95Ms: p95(downWork),
      draws: downWork.length,
      overTwiceControl: over(downIntervals),
      ok: p95(downWork) <= 8 && over(downIntervals) <= 0.01,
    },
    {
      name: 'work per frame while scrolling across',
      drawP95Ms: p95(acrossWork),
      draws: acrossWork.length,
      overTwiceControl: over(acrossIntervals),
      ok: p95(acrossWork) <= 8 && over(acrossIntervals) <= 0.01,
    },
    {
      name: 'a click on a cell to the selection drawn',
      p95Ms: p95(clicks),
      samples: clicks.length,
      boundMs: 2 * controlMedian,
      ok: clicks.length === 30 && p95(clicks) <= 2 * controlMedian,
    },
    {
      name: 'a wheel step to the scrolled repaint',
      p95Ms: p95(wheels),
      samples: wheels.length,
      boundMs: 2 * controlMedian,
      ok: wheels.length === 30 && p95(wheels) <= 2 * controlMedian,
    },
    {
      name: 'thumbnails for a screenful: the first batch, the screen',
      firstBatchMs: firstBatch,
      screenMs: screen,
      ok: firstBatch <= 250 && screen <= 2000,
    },
    {
      name: 'release to commit for a cell drag',
      p95Ms: p95(commits),
      samples: commits.length,
      boundMs: 50,
      // E-44: on a large scene this misses until M11 C11.1; stated in the receipt, not hidden.
      ok: commits.length === 10 && p95(commits) <= 50,
    },
  ];
  return {
    ok: rows.every((r) => r['ok'] === true),
    scene: { reused, columns: columns.length, frames: 9999, buildSeconds },
    control: { frames: control.length, medianMs: controlMedian },
    rows,
    phases,
  };
}
