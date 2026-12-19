// The Effect preview panel (06 §5.2; M7 C7.3b, design note reviews/M7-design-particles-window.md §8) over the scripted
// host: every control sends its one command and shows the kernel's answer; the picture is the kept one of the frame
// shown and goes the moment it is out of date; nothing of a project left stays.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import {
  createScriptedHost,
  fail,
  NO_PROJECT_STATE,
  ok,
  type ScriptedHost,
} from '../test-support/scriptedHost';
import { decodePreviewPicture, parsePreviewStatus, stepText, takesAway } from './effectPreviewModel';

afterEach(cleanup);

const state = (frame: number, scene = 'sc_1') => ({
  ...NO_PROJECT_STATE,
  project: {
    id: 'pr_1',
    name: 'Walk',
    path: '/p/Walk.animpkg',
    dirty: false,
    globalLibraryDirty: false,
    readOnly: false,
  },
  scene: { id: scene, name: 'Scene 1', frameCount: 96 },
  frame,
  mode: 'staging',
  startScreenVisible: false,
});

/** A TTPX answer (docs/canvas-format.md §25.9): a kept picture, or that none is kept. */
function ttpx(frame: number, kept: boolean, width = 4, height = 2): ArrayBuffer {
  const out = new ArrayBuffer(40 + (kept ? width * height * 4 : 0));
  const v = new DataView(out);
  v.setUint32(0, 0x54545058, false);
  for (const [at, n] of [
    [4, 1],
    [24, frame],
    [28, width],
    [32, height],
    [36, kept ? 1 : 2],
  ] as const)
    v.setUint32(at, n, true);
  return out;
}

/** The kernel the panel talks to. */
interface Kernel {
  frame: number;
  scene: string;
  options: { size: string; followCurrentFrame: boolean; defaultRange: string };
  status: Record<string, unknown>;
  /** The kept frames, `size/frame`. */
  kept: Set<string>;
  asked: string[];
  /** Holds the next picture until called. */
  hold: boolean;
  release: (() => void)[];
}
let k: Kernel;
beforeEach(() => {
  k = {
    frame: 12,
    scene: 'sc_1',
    options: { size: 'quarter', followCurrentFrame: true, defaultRange: 'single' },
    status: {
      rendering: false,
      cacheUsedMB: 0,
      cacheBudgetMB: 200,
      usedPercent: 0,
      cachedFrames: [],
      sizes: [
        { size: 'quarter', width: 480, height: 270 },
        { size: 'half', width: 960, height: 540 },
      ],
    },
    kept: new Set(['quarter/12']),
    asked: [],
    hold: false,
    release: [],
  };
});

const q = (id: string) => document.querySelector<HTMLElement>(`[data-tt-id="effectPreview.${id}"]`);
const el = (id: string) => {
  const e = q(id);
  if (!e) throw new Error(`no ${id}`);
  return e;
};
const caption = () => el('caption').textContent;
const shows = () =>
  (JSON.parse(q('picture')?.dataset['ttValue'] ?? '{}') as { frame?: number; size?: string }).frame;
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

async function mount(
  more: Record<string, (p: Record<string, unknown>) => unknown> = {},
): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(state(k.frame, k.scene)),
    'fx.preview.options.get': () => ok(k.options),
    'fx.preview.options.set': (p) => {
      k.options = { ...k.options, ...p };
      h.event('shell.effectPreview', k.options);
      return ok(k.options);
    },
    'fx.preview.status.get': () => ok(k.status),
    ...more,
  });
  const api = createHostApi(h);
  api.engine.previewPicture = async ({ frame, size }) => {
    k.asked.push(`${size}/${String(frame)}`);
    if (k.hold) await new Promise<void>((r) => k.release.push(r));
    return ttpx(frame, k.kept.has(`${size}/${String(frame)}`));
  };
  render(
    <HostProvider api={api}>
      <App floatPanel="effectPreview" />
    </HostProvider>,
  );
  await waitFor(() => {
    expect(caption()).toBe('Frame 12');
  });
  return h;
}
const goTo = (h: ScriptedHost, frame: number) => {
  k.frame = frame;
  act(() => {
    h.event('app.state.changed', { changed: ['frame'], state: state(frame, k.scene) });
  });
};
const rendered = (h: ScriptedHost, frame: number, size = 'quarter') => {
  k.kept.add(`${size}/${String(frame)}`);
  act(() => {
    h.event('fx.preview.frameRendered', { frame, size, jobId: 'job_1' });
  });
};
const tick = () =>
  act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });

describe('the Effect preview panel (06 §5.2)', () => {
  it('offers the ranges and the sizes with their pixels, and each choice is one command', async () => {
    const h = await mount();
    const texts = (id: string) => [...el(id).querySelectorAll('option')].map((o) => o.textContent);
    expect(texts('range')).toEqual(['Current frame', 'Playback range', 'From current frame']);
    await waitFor(() => {
      // A size that cannot be rendered has no pixels beside it.
      expect(texts('size')).toEqual(['Quarter (480 x 270)', 'Half (960 x 540)', 'Full']);
    });
    fireEvent.change(el('range'), { target: { value: 'playbackRange' } });
    fireEvent.change(el('size'), { target: { value: 'half' } });
    fireEvent.click(el('follow'));
    await waitFor(() => {
      expect(sent(h, 'fx.preview.options.set')).toEqual([
        { defaultRange: 'playbackRange' },
        { size: 'half' },
        { followCurrentFrame: false },
      ]);
      expect((el('range') as HTMLSelectElement).value).toBe('playbackRange');
      expect((el('size') as HTMLSelectElement).value).toBe('half');
      expect((el('follow') as HTMLInputElement).checked).toBe(false);
    });
    // Frames are kept by size: the quarter's picture is not shown for the half.
    expect(q('picture')).toBeNull();
    await waitFor(() => {
      expect(caption()).toBe('No preview of frame 12 at this size yet.');
    });
  });

  it("follows another caller's change of the settings", async () => {
    const h = await mount();
    k.options = { ...k.options, size: 'full' };
    act(() => {
      h.event('shell.effectPreview', k.options);
    });
    await waitFor(() => {
      expect((el('size') as HTMLSelectElement).value).toBe('full');
    });
    expect(sent(h, 'fx.preview.options.set')).toEqual([]);
  });

  it('Render becomes Stop with the step while a job runs, whoever started it, and says Stopping until it ended', async () => {
    const h = await mount();
    fireEvent.click(el('render'));
    await waitFor(() => {
      expect(sent(h, 'fx.preview.render')).toEqual([{}]);
    });
    const job = (over: object) => {
      k.status = { ...k.status, ...over };
      act(() => {
        h.event('job.progress', { jobId: 'job_1', commandId: 'fx.preview.render', state: 'running' });
      });
    };
    job({ rendering: true, jobId: 'job_1', step: 'frame 12 of 96', progress: 0.115 });
    await waitFor(() => {
      expect(el('step').textContent).toBe('Frame 12 of 96');
    });
    expect((el('progress') as HTMLProgressElement).value).toBeCloseTo(0.115);
    expect(q('render')).toBeNull();
    fireEvent.click(el('stop'));
    expect(el('stop').textContent).toBe('Stopping');
    expect((el('stop') as HTMLButtonElement).disabled).toBe(true);
    job({ step: 'frame 13 of 96' });
    await waitFor(() => {
      expect(el('step').textContent).toBe('Frame 13 of 96');
    });
    expect(el('stop').textContent, 'the job has not ended').toBe('Stopping');
    expect(sent(h, 'fx.preview.stop')).toEqual([{}]);
    // The kernel has taken the stop; the frame in hand is let go.
    k.status = { rendering: false, stopping: true, cacheUsedMB: 6, usedPercent: 3, sizes: [] };
    job({});
    await waitFor(() => {
      expect(q('step')).toBeNull();
    });
    expect([el('stop').textContent, q('render')]).toEqual(['Stopping', null]);
    k.status = { ...k.status, stopping: false };
    act(() => {
      h.event('job.finished', { jobId: 'job_1', commandId: 'fx.preview.render', state: 'cancelled' });
    });
    await waitFor(() => {
      expect(el('render').textContent).toBe('Render');
    });
    expect(q('step')).toBeNull();
    // The next job is not taken for the one that was stopped.
    job({ rendering: true, jobId: 'job_2', step: '', progress: 0 });
    await waitFor(() => {
      expect(el('stop').textContent).toBe('Stop');
    });
    expect(el('step').textContent).toBe('Starting');
  });

  it('a job that failed says why, until the next one', async () => {
    const h = await mount();
    const end = (state: string, error?: object) => {
      act(() => {
        h.event('job.finished', { jobId: 'job_1', commandId: 'fx.preview.render', state, error });
      });
    };
    end('failed', { code: 'limit.exceeded', message: 'the picture needs too much memory' });
    await waitFor(() => {
      expect(q('failed')?.textContent).toBe('The render ended: the picture needs too much memory');
    });
    end('completed');
    await waitFor(() => {
      expect(q('failed')).toBeNull();
    });
  });

  it('Clear Cache shows the use, and an empty cache says so', async () => {
    const h = await mount();
    const clear = el('clear') as HTMLButtonElement;
    expect([clear.disabled, clear.title, clear.textContent]).toEqual([
      true,
      'The cache is empty.',
      'Clear Cache (0 %)',
    ]);
    k.status = { ...k.status, cacheUsedMB: 24.7, usedPercent: 12.4 };
    rendered(h, 13);
    await waitFor(() => {
      expect(clear.textContent).toBe('Clear Cache (12.4 %)');
    });
    fireEvent.click(clear);
    await waitFor(() => {
      expect(sent(h, 'fx.preview.cache.delete')).toEqual([{}]);
    });
  });

  it('follows the current frame, and shows a frame the moment it is rendered', async () => {
    const h = await mount();
    expect(shows()).toBe(12);
    goTo(h, 13);
    await waitFor(() => {
      expect(caption()).toBe('No preview of frame 13 at this size yet.');
    });
    expect(q('picture')).toBeNull();
    rendered(h, 14);
    rendered(h, 13, 'half');
    await tick();
    expect(caption(), 'another frame, another size').toBe('No preview of frame 13 at this size yet.');
    rendered(h, 13);
    await waitFor(() => {
      expect(shows()).toBe(13);
    });
  });

  it('not following, it keeps its frame, then shows each one as it is rendered', async () => {
    const h = await mount();
    fireEvent.click(el('follow'));
    await waitFor(() => {
      expect((el('follow') as HTMLInputElement).checked).toBe(false);
    });
    goTo(h, 40);
    await tick();
    expect(shows()).toBe(12);
    rendered(h, 3);
    await waitFor(() => {
      expect(shows()).toBe(3);
    });
    rendered(h, 4);
    await waitFor(() => {
      expect(shows()).toBe(4);
    });
    // Following again: the current frame at once.
    k.kept.add('quarter/40');
    fireEvent.click(el('follow'));
    await waitFor(() => {
      expect(shows()).toBe(40);
    });
  });

  it('cleared while the next frame is on its way, it keeps the picture shown, not the playhead (ruling G-63 item 4)', async () => {
    const h = await mount();
    await tick();
    expect(shows()).toBe(12);
    // The playhead moves on and its picture is held on the way.
    k.hold = true;
    k.kept.add('quarter/13');
    const before = k.asked.length;
    goTo(h, 13);
    await waitFor(() => {
      expect(k.asked.length).toBe(before + 1);
    });
    const late = k.release;
    k.release = [];
    k.hold = false;
    fireEvent.click(el('follow'));
    await waitFor(() => {
      expect((el('follow') as HTMLInputElement).checked).toBe(false);
    });
    late.forEach((r) => {
      r();
    });
    await tick();
    await tick();
    expect(shows(), 'the answer for 13 came after the box was cleared').toBe(12);
    expect(caption()).toBe('Frame 12');
    // The playhead goes on; the panel stays until a render finishes a frame.
    goTo(h, 14);
    await tick();
    expect(shows()).toBe(12);
    rendered(h, 5);
    await waitFor(() => {
      expect(shows()).toBe(5);
    });
  });

  it('cleared by a click while the settings command is still on its way, an answer landing meanwhile is not shown', async () => {
    // Ruling G-67 item 1: the box is the person's at the click; the command's answer, its event and the read of the
    // settings after it come later, and a large picture that lands between the click and them is for the frame left.
    let answer: (() => void) | null = null;
    const h = await mount({
      'fx.preview.options.set': async (p) => {
        await new Promise<void>((r) => {
          answer = r;
        });
        k.options = { ...k.options, ...p };
        h.event('shell.effectPreview', k.options);
        return ok(k.options);
      },
    });
    await tick();
    expect(shows()).toBe(12);
    k.hold = true;
    k.kept.add('quarter/13');
    k.kept.add('quarter/20');
    const before = k.asked.length;
    goTo(h, 13);
    await waitFor(() => {
      expect(k.asked.length).toBe(before + 1);
    });
    const late = k.release;
    k.release = [];
    k.hold = false;
    fireEvent.click(el('follow'));
    const atClick = (el('follow') as HTMLInputElement).checked;
    expect(answer, 'the command is on its way').not.toBeNull();
    late.forEach((r) => {
      r();
    });
    await tick();
    await tick();
    expect(shows(), 'the answer for 13 landed before the command answered').toBe(12);
    expect(atClick, 'the box shows the click at once').toBe(false);
    act(() => {
      answer?.();
    });
    await waitFor(() => {
      expect(k.options.followCurrentFrame).toBe(false);
    });
    await tick();
    await tick();
    expect((el('follow') as HTMLInputElement).checked).toBe(false);
    expect(shows()).toBe(12);
    goTo(h, 20);
    await tick();
    expect(shows(), 'the playhead moves on and the frame shown stays').toBe(12);
    expect(caption()).toBe('Frame 12');
  });

  it('an invalidated frame goes at once, also one that was on its way', async () => {
    const h = await mount();
    k.kept.clear();
    act(() => {
      h.event('fx.preview.invalidated', { frames: [3, 4] });
    });
    expect(shows(), 'other frames went').toBe(12);
    act(() => {
      h.event('fx.preview.invalidated', { frames: 'all' });
    });
    expect(q('picture')).toBeNull();
    expect(caption()).toBe('No preview of frame 12 at this size yet.');
    await tick();
    // A picture asked for before the edit, answered after it.
    k.hold = true;
    k.kept.add('quarter/20');
    const before = k.asked.length;
    goTo(h, 20);
    await waitFor(() => {
      expect(k.asked.length).toBe(before + 1);
    });
    const late = k.release;
    k.hold = false;
    act(() => {
      h.event('fx.preview.invalidated', { frames: 'all' });
    });
    k.kept.clear();
    const kept = k.kept;
    kept.add('quarter/20');
    late.forEach((r) => {
      r();
    });
    kept.clear();
    await tick();
    expect(q('picture')).toBeNull();
    expect(caption()).toBe('No preview of frame 20 at this size yet.');
  });

  it('asks one picture at a time, the newest frame next (a played scene)', async () => {
    const h = await mount();
    await tick();
    k.asked = [];
    k.hold = true;
    goTo(h, 13);
    await tick();
    for (let f = 14; f <= 30; f++) goTo(h, f);
    await tick();
    expect(k.asked).toEqual(['quarter/13']);
    k.hold = false;
    k.release.forEach((r) => {
      r();
    });
    await waitFor(() => {
      expect(caption()).toBe('No preview of frame 30 at this size yet.');
    });
    expect(k.asked).toEqual(['quarter/13', 'quarter/30']);
  });

  it('another project: the picture, the frame number, the step and the use go at once, a late picture too', async () => {
    const h = await mount();
    k.status = {
      ...k.status,
      rendering: true,
      jobId: 'job_1',
      step: 'frame 2 of 9',
      progress: 0.1,
      cacheUsedMB: 9,
      usedPercent: 4.5,
    };
    act(() => {
      h.event('job.progress', { jobId: 'job_1', commandId: 'fx.preview.render', state: 'running' });
    });
    await waitFor(() => {
      expect(el('step').textContent).toBe('Frame 2 of 9');
    });
    k.hold = true;
    rendered(h, 12);
    await tick();
    const late = [...k.release];
    expect(late.length).toBeGreaterThan(0);
    k.hold = false;
    k.kept.clear();
    h.handlers['fx.preview.status.get'] = () => fail('project.notOpen', 'no project');
    h.handlers['fx.preview.options.get'] = () => fail('project.notOpen', 'no project');
    act(() => {
      h.event('project.closed', {});
    });
    expect(q('picture')).toBeNull();
    expect(q('step')).toBeNull();
    expect(el('clear').textContent).toBe('Clear Cache (0 %)');
    late.forEach((r) => {
      r();
    });
    await tick();
    expect(q('picture')).toBeNull();
  });

  it('a size the kernel refuses says why in the place of the picture', async () => {
    const h = await mount();
    const api = {
      code: 'fx.previewSizeUnavailable',
      message: 'a frame of 8192 x 8192 pixels is larger than the cache',
    };
    const asked = k.asked;
    k.options = { ...k.options, size: 'full' };
    k.asked = new Proxy(asked, {
      get(t, p, r) {
        if (p === 'push')
          return (a: string) => {
            if (a.startsWith('full')) throw Object.assign(new Error(JSON.stringify(api)), api);
            return t.push(a);
          };
        return Reflect.get(t, p, r) as unknown;
      },
    });
    act(() => {
      h.event('shell.effectPreview', k.options);
    });
    await waitFor(() => {
      expect(caption()).toContain('larger than the cache');
    });
  });
});

describe('its answers', () => {
  it('a picture is refused by its magic, version, flags and length', () => {
    expect(decodePreviewPicture(ttpx(7, true))).toMatchObject({ frame: 7, width: 4, height: 2 });
    expect(decodePreviewPicture(ttpx(7, false)).rgba).toBeNull();
    const bad = (at: number, n: number) => () => {
      const b = ttpx(7, true);
      new DataView(b).setUint32(at, n, true);
      return decodePreviewPicture(b);
    };
    expect(bad(0, 1)).toThrow('magic');
    expect(bad(4, 2)).toThrow('version');
    expect(bad(36, 0)).toThrow('flags');
    expect(bad(36, 3)).toThrow('flags');
    expect(bad(36, 2)).toThrow('size');
    expect(bad(28, 5)).toThrow('size');
    expect(bad(28, 0)).toThrow('size');
    expect(() => decodePreviewPicture(new ArrayBuffer(12))).toThrow('magic');
  });

  it('the notice of gone frames, and the words of a step', () => {
    expect(takesAway({ frames: 'all' }, 3)).toBe(true);
    expect(takesAway({ frames: [2, 3] }, 3)).toBe(true);
    expect(takesAway({ frames: [2] }, 3)).toBe(false);
    expect(stepText('frame 2 of 9')).toBe('Frame 2 of 9');
    expect(parsePreviewStatus({ rendering: false, jobId: 'x' }).job).toBeNull();
  });
});
