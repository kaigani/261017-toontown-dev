// M8 C8.1b, the sync receipt (SI-281; design note 1 §7): `toontown --timing-check <out> --timing-check-budgets
// --timing-check-only sync`, a diagnostics build on a workstation with an output device (CI runners have none). Not
// product code: absent from the default build.
//
// The sample document gets the host's click track (65 s, 60 dB down) at frame 1; three runs of 60 s play the scene at
// its own rate with sound: the first after the app starts (cold, Force Frame Rate on), a second (warm, on) and a third
// (warm, off: the picture may lag and the audio re-positions). At every frame the Timeline presents (the animation
// frame after its draw shows a new current frame: the canvas is painted next), the window asks the host what the
// output reports, so each sample is a triple (present time, device position, frame).
//
// The quantity SI-281 bounds: the distance between the mix sample heard at the present and the presented frame's
// scene time `[(f - 1)/fps, f/fps)`, zero inside it. The bound: p95 at most half a frame and at most 22 ms, p99 at most
// one frame. The offset from the frame's start is reported beside it.
import type { HostApi } from '../ipc';
import type { SyncHeard } from '../ipc/spikeApi';

type Json = Record<string, unknown>;
interface Draw {
  readonly at: number;
  readonly currentFrame: number;
}
interface Sample {
  readonly frame: number;
  readonly at: number;
  readonly heard: SyncHeard;
}

const MIX_RATE = 48_000;
const RUN_MS = 60_000;

const animationFrame = () =>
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

/** The first mix sample of frame `f` (1-based) at `fps` (`tt_audio::scrub::frame_span`). */
export function frameStart(f: number, fps: number): number {
  return Math.max(0, Math.floor(((f - 1) / fps) * MIX_RATE));
}

/** The distance in milliseconds between a heard mix sample and frame `f`'s scene time (zero inside it). */
export function distanceMs(heard: number, f: number, fps: number): number {
  const a = frameStart(f, fps);
  const b = frameStart(f + 1, fps);
  if (heard < a) return ((a - heard) * 1000) / MIX_RATE;
  if (heard >= b) return ((heard - b + 1) * 1000) / MIX_RATE;
  return 0;
}

/** One run's figures against SI-281's interim. */
export function summarise(samples: readonly Sample[], fps: number): Json {
  const heard = samples.filter((s) => s.heard.heard?.run === true && s.heard.heard.mixSample !== null);
  const distances = heard.map((s) => distanceMs(s.heard.heard?.mixSample ?? 0, s.frame, fps));
  const offsets = heard.map(
    (s) => (((s.heard.heard?.mixSample ?? 0) - frameStart(s.frame, fps)) * 1000) / MIX_RATE,
  );
  const period = 1000 / fps;
  const half = Math.min(period / 2, 22);
  const p95 = quantile(distances, 0.95);
  const p99 = quantile(distances, 0.99);
  const leads = heard.map((s) => ((s.heard.heard?.lead ?? 0) * 1000) / MIX_RATE);
  const underruns = (samples.at(-1)?.heard.heard?.underruns ?? 0) - (samples[0]?.heard.heard?.underruns ?? 0);
  return {
    presented: samples.length,
    withSound: heard.length,
    distanceMs: { p50: quantile(distances, 0.5), p95, p99, max: Math.max(...distances, 0) },
    // The other readings of "the frame's time" (SI-281 reads its span): the offset from the frame's first sample, and
    // the distance from its start and from its middle.
    offsetFromFrameStartMs: {
      p1: quantile(offsets, 0.01),
      p5: quantile(offsets, 0.05),
      p50: quantile(offsets, 0.5),
      p95: quantile(offsets, 0.95),
      p99: quantile(offsets, 0.99),
    },
    distanceFromStartMs: {
      p95: quantile(
        offsets.map((o) => Math.abs(o)),
        0.95,
      ),
      p99: quantile(
        offsets.map((o) => Math.abs(o)),
        0.99,
      ),
    },
    distanceFromMiddleMs: {
      p95: quantile(
        offsets.map((o) => Math.abs(o - period / 2)),
        0.95,
      ),
      p99: quantile(
        offsets.map((o) => Math.abs(o - period / 2)),
        0.99,
      ),
    },
    leadMs: { p50: quantile(leads, 0.5), max: Math.max(...leads, 0) },
    underruns,
    bound: { p95Ms: half, p99Ms: period },
    ok: heard.length > 0 && heard.length >= samples.length * 0.95 && p95 <= half && p99 <= period,
  };
}

export async function runSyncCheck(host: HostApi, workDir: string | null): Promise<Json> {
  const engine = host.engine;
  const run = async (command: string, params: Json): Promise<Json> => {
    const env = await engine.run(command, params).done;
    if (env.status !== 'ok')
      throw new Error(`${command}: ${env.error?.code ?? 'error'} ${env.error?.message ?? ''}`);
    return (env.result ?? {}) as Json;
  };
  const draws: Draw[] = [];
  (window as unknown as { __ttTimelineDraws?: Draw[] }).__ttTimelineDraws = draws;
  const path = await host.timingSyncPrepare(workDir ?? '.');
  await run('sound.import', { path, frame: 1 });
  await run('window.panel.set', { panelId: 'timeline', visible: true, focus: true });
  await run('sound.playback.set', { enabled: true });
  await run('playback.rate.set', { fps: 'project' });
  await run('playback.loop.set', { enabled: false });
  const state = await run('playback.state.get', {});
  const fps = Number((state['rate'] as Json | undefined)?.['fps'] ?? 24);
  const cases = [
    { name: 'cold, Force Frame Rate on', force: true },
    { name: 'warm, Force Frame Rate on', force: true },
    { name: 'warm, Force Frame Rate off', force: false },
  ];
  const rows: Json[] = [];
  for (const c of cases) {
    await run('playback.forceRate.set', { enabled: c.force });
    await run('timeline.currentFrame.set', { frame: 1 });
    await sleep(300);
    const samples: Sample[] = [];
    let seen = draws.length;
    let shown = 1;
    const began = performance.now();
    const start = await engine.run('playback.start', { fromFrame: 1 }).done;
    const warnings = start.warnings.map((w) => w.code);
    while (performance.now() - began < RUN_MS) {
      const at = await animationFrame();
      const fresh = draws.slice(seen);
      seen = draws.length;
      const last = fresh.at(-1);
      if (last && last.currentFrame !== shown) {
        shown = last.currentFrame;
        samples.push({ frame: shown, at, heard: await host.timingSyncHeard() });
      }
    }
    await run('playback.stop', {});
    rows.push({ name: c.name, warnings, ...summarise(samples, fps) });
    await sleep(500);
  }
  return {
    ok: rows.every((r) => r['ok'] === true),
    fps,
    runMs: RUN_MS,
    rows,
  };
}
