// Reads answered out of order (CI run 45035198984, the D-39 row "Pen panel > New" on macOS): the desktop host serves a
// window's calls concurrently (`run_command` is asynchronous), so a read a surface began earlier can answer after one it
// began later. A surface that reads again on each kernel event therefore keeps only its newest read's answers: each
// read takes a ticket, and its answers apply only while no newer read has begun. The newest read began after the
// newest event the surface heard, so what it shows is never older than that event.
//
// A project left (docs/canvas-format.md §24.8; ruling G-51 item 2): an answer still on its way at `project.opened` or
// `project.closed` is of the project before it, and the next project may have the same ids at the same revisions. The
// notice ends every ticket of the window and no read waits for one begun before it. The engine mirror calls
// `projectLeft` before any surface hears the notice, so a surface that reads a project reads it again there. A gate of
// what is no project's (a preference, the application's presets) is made with `'window'` and keeps its answers.
import { useState } from 'react';

/** How many times this window's project has been replaced. */
let projects = 0;

/** The project was opened or closed: what is in flight is of the one before. */
export function projectLeft(): void {
  projects += 1;
}

/** What a gate's answers are of. */
export type ReadOf = 'project' | 'window';

/** A gate for one surface's reads: call it when a read begins; the function it returns says whether that read is
 *  still the newest one (its answers apply) or a newer read has begun since (its answers are dropped). */
export type ReadGate = () => () => boolean;

export function readGate(of: ReadOf = 'project'): ReadGate {
  let newest = 0;
  return () => {
    newest += 1;
    const ticket = newest;
    const project = projects;
    return () => ticket === newest && (of === 'window' || project === projects);
  };
}

/** The component's read gate, the same for its whole life. */
export function useReadGate(of: ReadOf = 'project'): ReadGate {
  const [gate] = useState(() => readGate(of));
  return gate;
}

// Ruling F-82 item 3 (design note 10 §9a): a read a per-frame trigger asks for is never asked again while the same read
// from the same component is in flight. On a slow machine the answers take longer than a played frame; without the
// bound every frame queued its own read and the window fell further behind for as long as playback ran (the D-39
// playStop row, up to 503 s on the GPU-less runner).

/** One component's queue for one read kind: `queue(read)` runs `read` (which returns the read's promise) at once when
 *  nothing is in flight; otherwise it keeps the newest `read` and runs it once the one in flight settles (latest wins:
 *  at most one more read). A read begun in the project before this one is not waited for. */
export type ReadQueue = (read: () => Promise<unknown>) => void;

export function readQueue(): ReadQueue {
  let inFlight: { readonly project: number } | null = null;
  let next: (() => Promise<unknown>) | null = null;
  const run: ReadQueue = (read) => {
    if (inFlight?.project === projects) {
      next = read;
      return;
    }
    const mine = { project: projects };
    inFlight = mine;
    next = null;
    let p: Promise<unknown>;
    try {
      p = read();
    } catch {
      p = Promise.resolve();
    }
    void p
      .catch(() => undefined)
      .then(() => {
        if (inFlight !== mine) return;
        inFlight = null;
        const again = next;
        next = null;
        if (again) run(again);
      });
  };
  return run;
}

/** The component's queue for one read kind, the same for its whole life. */
export function useReadQueue(): ReadQueue {
  const [queue] = useState(readQueue);
  return queue;
}
