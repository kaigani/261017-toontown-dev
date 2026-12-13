// C43B-R2-06 (01 §9.5 lines 925-927): the status bar's jobs segment opens the progress window, which lists every running
// job with its title, step and fraction, and a Cancel that sends `job.cancel {jobId}` where the job is cancellable, an
// agent session's jobs included (SI-160). An agent's job opens the window by itself; it closes when no job runs.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, fail, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';

afterEach(cleanup);

/** The element, or a failure naming what is absent. */
function must<T>(v: T | null | undefined, what: string): T {
  if (v === null || v === undefined) throw new Error(`absent: ${what}`);
  return v;
}

const PROJECT_STATE = {
  ...NO_PROJECT_STATE,
  project: {
    id: 'pr_1',
    name: 'Walk',
    path: '/p/Walk.animpkg',
    dirty: false,
    globalLibraryDirty: false,
    readOnly: false,
  },
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

const job = (jobId: string, session: string, cancellable: boolean, progress = 0.5) => ({
  jobId,
  commandId: 'render.range.run',
  state: 'running',
  progress,
  message: `step of ${jobId}`,
  session,
  cancellable,
});

function setup() {
  let jobs: unknown[] = [];
  const h = createScriptedHost({
    'app.state.get': () => ok(PROJECT_STATE),
    'agent.server.status': () =>
      ok({ enabled: true, sessions: [{ sessionId: 's1', client: 'mcp-client', policy: 'assist' }] }),
    'job.list': () => ok(jobs),
    'job.cancel': (p) => ok({ jobId: p['jobId'] }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  const set = (next: unknown[]) => {
    jobs = next;
    act(() => {
      h.event('job.progress', {});
    });
  };
  return { h, set };
}

describe('the progress window (C43B-R2-06)', () => {
  it('opens for an agent job and cancels it; a job past its commit point offers no Cancel', async () => {
    const { h, set } = setup();
    await screen.findByRole('toolbar', { name: 'Main toolbar' });
    set([job('job-1', 'agent:s1', true, 0.25), job('job-2', 'user', false, 0.8)]);
    const win = await screen.findByRole('dialog', { name: 'Jobs' });
    expect(win.getAttribute('aria-modal')).toBe('false');
    const segment = document.querySelector<HTMLButtonElement>('[data-tt-id="status.jobs"]');
    expect(segment?.textContent).toBe('2 jobs running');
    expect(within(win).getByText(/\(Agent: mcp-client\)/)).toBeTruthy();
    expect(within(win).getByText('step of job-1')).toBeTruthy();
    expect(win.querySelector('[data-tt-id="jobsWindow.progress.job-1"]')?.getAttribute('data-tt-value')).toBe(
      '25',
    );
    expect(win.querySelector('[data-tt-id="jobsWindow.cancel.job-2"]')).toBeNull();
    const cancel = win.querySelector<HTMLButtonElement>('[data-tt-id="jobsWindow.cancel.job-1"]');
    expect(cancel?.getAttribute('data-tt-params')).toBe('{"jobId":"job-1"}');
    fireEvent.click(must(cancel, 'Cancel'));
    await waitFor(() => {
      expect(h.actions().filter((a) => a.command === 'job.cancel')).toEqual([
        expect.objectContaining({ command: 'job.cancel', params: { jobId: 'job-1' } }),
      ]);
    });
    // No job left: the window closes and the segment is empty.
    set([]);
    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Jobs' })).toBeNull();
    });
    expect(segment?.textContent).toBe('');
    expect(segment?.disabled).toBe(true);
  });

  it("the window's own job does not open it; the segment opens and closes it", async () => {
    const { set } = setup();
    await screen.findByRole('toolbar', { name: 'Main toolbar' });
    set([job('job-3', 'user', true)]);
    const segment = document.querySelector<HTMLButtonElement>('[data-tt-id="status.jobs"]');
    await waitFor(() => {
      expect(segment?.textContent).toBe('1 job running');
    });
    expect(screen.queryByRole('dialog', { name: 'Jobs' })).toBeNull();
    fireEvent.click(must(segment, 'jobs segment'));
    const win = await screen.findByRole('dialog', { name: 'Jobs' });
    expect(win.querySelector('[data-tt-id="jobsWindow.cancel.job-3"]')).not.toBeNull();
    fireEvent.click(must(segment, 'jobs segment'));
    expect(screen.queryByRole('dialog', { name: 'Jobs' })).toBeNull();
  });

  // Ruling F-134 item 1: a job may see a cancel late (a skin's preparation is not divided, design note 12 §12), so the
  // person's click is acknowledged at once: the step reads "Cancelling…" and Cancel is disabled until the job ends,
  // even while the kernel's record still says the job runs; a refused cancel gives the row back.
  it('a Cancel is acknowledged at once and stays so until the job ends; a refused one is given back', async () => {
    let refuse = false;
    let jobs: unknown[] = [];
    const h = createScriptedHost({
      'app.state.get': () => ok(PROJECT_STATE),
      'agent.server.status': () => ok({ enabled: true, sessions: [] }),
      'job.list': () => ok(jobs),
      'job.cancel': (p) => (refuse ? fail('job.notFound', 'gone') : ok({ jobId: p['jobId'] })),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App />
      </HostProvider>,
    );
    const set = (next: unknown[]) => {
      jobs = next;
      act(() => {
        h.event('job.progress', {});
      });
    };
    await screen.findByRole('toolbar', { name: 'Main toolbar' });
    set([{ ...job('job-6', 'user', true), commandId: 'canvas_skin', message: 'Preparing the skin' }]);
    const segment = must(document.querySelector<HTMLButtonElement>('[data-tt-id="status.jobs"]'), 'segment');
    await waitFor(() => {
      expect(segment.textContent).toBe('1 job running');
    });
    fireEvent.click(segment);
    const win = await screen.findByRole('dialog', { name: 'Jobs' });
    const step = () => win.querySelector('[data-tt-id="jobsWindow.step.job-6"]')?.textContent;
    const cancel = () => win.querySelector<HTMLButtonElement>('[data-tt-id="jobsWindow.cancel.job-6"]');
    expect(step()).toBe('Preparing the skin');
    fireEvent.click(must(cancel(), 'Cancel'));
    expect(step()).toBe('Cancelling…');
    expect(cancel()?.disabled).toBe(true);
    // The kernel's record: still running, its Cancel no longer offered (the request recorded), no progress yet.
    set([{ ...job('job-6', 'user', false), commandId: 'canvas_skin', message: 'Preparing the skin' }]);
    await waitFor(() => {
      expect(h.actions().filter((a) => a.command === 'job.cancel')).toHaveLength(1);
    });
    expect(step()).toBe('Cancelling…');
    expect(cancel()?.disabled).toBe(true);
    set([]);
    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Jobs' })).toBeNull();
    });
    // A refused cancel: the row is given back with its own step and an enabled Cancel.
    refuse = true;
    set([{ ...job('job-7', 'user', true), message: 'Rendering' }]);
    await waitFor(() => {
      expect(segment.textContent).toBe('1 job running');
    });
    fireEvent.click(segment);
    const again = await screen.findByRole('dialog', { name: 'Jobs' });
    fireEvent.click(must(again.querySelector('[data-tt-id="jobsWindow.cancel.job-7"]'), 'Cancel'));
    // The refusal is surfaced as every refused action is (a message box); the row comes back once it is answered.
    fireEvent.click(await screen.findByRole('button', { name: 'OK' }));
    await waitFor(() => {
      expect(again.querySelector('[data-tt-id="jobsWindow.step.job-7"]')?.textContent).toBe('Rendering');
    });
    expect(again.querySelector<HTMLButtonElement>('[data-tt-id="jobsWindow.cancel.job-7"]')?.disabled).toBe(
      false,
    );
  });

  // Ruling F-132 item 1 (C63B-R1B-02): the status bar clips its own overflow, so a popup inside it was invisible and a
  // click at its Cancel reached the view beneath. Both status-bar popups are outside the bar (in the page's body),
  // placed above their segments. The OS form's row proves the visibility: a hit test at Cancel's centre is Cancel.
  it('the progress window and the agent sessions are outside the status bar, placed above their segments', async () => {
    const { set } = setup();
    await screen.findByRole('toolbar', { name: 'Main toolbar' });
    set([job('job-4', 'agent:s1', true)]);
    const win = await screen.findByRole('dialog', { name: 'Jobs' });
    const bar = must(document.querySelector('[data-tt-id="statusBar"]'), 'status bar');
    expect(bar.contains(win)).toBe(false);
    expect(win.parentElement).toBe(document.body);
    expect(win.style.right).toMatch(/^\d+px$/);
    expect(win.style.bottom).toMatch(/^\d+px$/);
    fireEvent.click(must(document.querySelector('[data-tt-id="agent.toggle"]'), 'agent toggle'));
    const sessions = await screen.findByRole('dialog', { name: 'Agent sessions' });
    expect(bar.contains(sessions)).toBe(false);
    expect(sessions.parentElement).toBe(document.body);
    expect(sessions.style.bottom).toMatch(/^\d+px$/);
  });

  // Ruling F-132 item 2: the jobs segment is the bar's last, present (its width reserved) while no job runs, so the
  // agent indicator's text growing never moves it and a job's start never moves it under the pointer.
  it("the jobs segment is the status bar's last, there before any job runs", async () => {
    const { set } = setup();
    await screen.findByRole('toolbar', { name: 'Main toolbar' });
    const bar = must(document.querySelector('[data-tt-id="statusBar"]'), 'status bar');
    const segment = must(
      document.querySelector<HTMLButtonElement>('[data-tt-id="status.jobs"]'),
      'jobs segment',
    );
    expect(segment.className).toBe('status-jobs');
    expect(bar.lastElementChild?.contains(segment)).toBe(true);
    set([job('job-5', 'user', true)]);
    await waitFor(() => {
      expect(segment.textContent).toBe('1 job running');
    });
    expect(document.querySelector('[data-tt-id="status.jobs"]')).toBe(segment);
    expect(bar.lastElementChild?.contains(segment)).toBe(true);
  });
});
