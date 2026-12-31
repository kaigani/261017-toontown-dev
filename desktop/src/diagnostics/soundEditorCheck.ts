// M8 C8.1b: the sound element editor's three-way rows (plan "Three-way gesture equivalence"; design note 6 §3, §4),
// run by `toontown --timing-check` after the Timeline's cases (a diagnostics build only; not product code). The
// editor's gestures are the window's own (no kernel interpreter: the window plans the commands, `gesture.ts`), so the
// three ways are:
//
// 1. the gesture through the window's event path: pointer events dispatched on the editor's canvas, or, with
//    `external`, real OS input at the points the window publishes (`window.__ttTimingCheck`, as the Timeline's cases);
//    the commands the window sent are recorded, with the pointer's samples as the canvas received them;
// 2. the planner replayed on those samples from the state the gesture started from: its commands must be exactly the
//    ones the window sent;
// 3. those commands run directly (an agent's way) from the same start (the editor closed without its edits and
//    opened again): the editor's state and working copy must be exactly the window's, and the document untouched.
//
// Each case starts from the sample document (reopened) with the editor open on its "Dialogue" (one placement, frames
// 1-8, `line1.wav`, in 0 s, out 2.5 s) at zoom 25 (or the case's own). The axes may be scrolled (C81B-R1S-02): the
// points, the planner's replay and the release are all in the scroll each canvas publishes (`data-tt-scroll`) at the
// press, and its height (the current-sound panel is lower in a low dock).
import type { HostApi } from '../ipc';
import type { EngineApi } from '../ipc/engine';
import {
  elementDrag,
  elementTarget,
  ELEMENT,
  frameLeft,
  framePx,
  levelY,
  SOURCE_HEIGHT,
  sourceDrag,
  sourceTarget,
  timeX,
  type Command,
} from '../soundEditor/gesture';
import { parseEditorState, parsePlacements, shownKey, type EditorPlacement } from '../soundEditor/model';

type Json = Record<string, unknown>;
interface Point {
  readonly x: number;
  readonly y: number;
}
type Panel = 'element' | 'source';

const DIALOGUE = 'scene:"Intro"/element:"Dialogue"';
const P1 = `${DIALOGUE}/placement:#1`;
/** The editor's zoom for the cases: 8 px a frame, 80 px a second (the out-point at 2.5 s lies at x 200). */
const ZOOM = 25;
const PANEL_ID: Record<Panel, string> = {
  element: 'soundEditor.elementPanel',
  source: 'soundEditor.sourcePanel',
};
/** The commands the editor's gestures send (`GestureCommandId`): the recorder keeps these. */
const GESTURE = new Set([
  'sound.editor.state.set',
  'sound.placement.move',
  'sound.placement.trim',
  'sound.placement.set',
  'sound.envelope.point.add',
  'sound.envelope.point.move',
  'sound.envelope.point.remove',
]);

interface Geometry {
  /** A frame's centre and left edge on the element panel. */
  frame(f: number): number;
  edge(f: number): number;
  /** The middle of the placements' bars, and of the frame ruler. */
  readonly barY: number;
  readonly rulerY: number;
  /** A source time's x and a level's y on the current-sound panel. */
  time(t: number): number;
  level(l: number): number;
  readonly sourceHeight: number;
}

/** The scroll a canvas publishes (C81B-R1S-02). */
function scrollOf(e: HTMLElement | null): number {
  const v = Number(e?.dataset['ttScroll'] ?? 0);
  return Number.isFinite(v) ? v : 0;
}

interface EditorCase {
  readonly name: string;
  readonly spec: string;
  readonly panel: Panel;
  /** The command the window's commands must hold (the case reaches the gesture it names); null: nothing is sent. */
  readonly command: string | null;
  /** Commands run on the open editor before the gesture (they must make no new placement: the direct run's start is
   *  made again the same way, and a new placement's id would differ). */
  readonly setup?: readonly [string, Json][];
  readonly points: (g: Geometry) => Point[];
  readonly shift?: boolean;
  /** Escape before the release: nothing may be sent or change. */
  readonly escape?: boolean;
  /** The editor's zoom for the case (else ZOOM). */
  readonly zoom?: number;
  /** A horizontal wheel turn on the case's canvas before the gesture (pixels; C81B-R1S-02). */
  readonly wheel?: number;
  /** The case's axis must be scrolled at the press (it reaches content past the first view; C81B-R1S-02). */
  readonly scrolled?: boolean;
}

const MID = ELEMENT.barTop + ELEMENT.barHeight / 2;

export const EDITOR_CASES: readonly EditorCase[] = [
  {
    name: 'sound editor: a ruler click sets the current frame',
    spec: '07 §9.2; design note 6 of M8 §3',
    panel: 'element',
    command: 'sound.editor.state.set',
    points: (g) => [
      { x: g.frame(5), y: g.rulerY },
      { x: g.frame(5), y: g.rulerY },
    ],
  },
  {
    name: 'sound editor: a click on a placement selects it',
    spec: '07 §9.2; design note 6 of M8 §3',
    panel: 'element',
    command: 'sound.editor.state.set',
    points: (g) => [
      { x: g.frame(4), y: g.barY },
      { x: g.frame(4), y: g.barY },
    ],
  },
  {
    name: 'sound editor: a placement dragged',
    spec: '07 §9.2; design note 6 of M8 §3',
    panel: 'element',
    command: 'sound.placement.move',
    points: (g) => [
      { x: g.frame(3), y: g.barY },
      { x: g.frame(4), y: g.barY },
      { x: g.frame(6), y: g.barY },
    ],
  },
  {
    name: 'sound editor: a placement’s start handle dragged',
    spec: '07 §9.2; design note 6 of M8 §3',
    panel: 'element',
    command: 'sound.placement.move',
    points: (g) => [
      { x: g.edge(1) + 2, y: g.barY },
      { x: g.edge(2) + 2, y: g.barY },
      { x: g.edge(3) + 2, y: g.barY },
    ],
  },
  {
    name: 'sound editor: a placement’s stop handle dragged',
    spec: '07 §9.2; design note 6 of M8 §3',
    panel: 'element',
    command: 'sound.placement.trim',
    points: (g) => [
      { x: g.edge(9) - 2, y: g.barY },
      { x: g.edge(10) - 2, y: g.barY },
      { x: g.edge(12) - 2, y: g.barY },
    ],
  },
  {
    name: 'sound editor: Escape during a placement drag sends nothing',
    spec: '01 §6.1; design note 6 of M8 §3',
    panel: 'element',
    command: null,
    escape: true,
    points: (g) => [
      { x: g.frame(3), y: g.barY },
      { x: g.frame(5), y: g.barY },
      { x: g.frame(7), y: g.barY },
    ],
  },
  {
    name: 'sound editor: the in-point handle dragged',
    spec: '07 §9.3; design note 6 of M8 §4',
    panel: 'source',
    command: 'sound.placement.set',
    points: (g) => [
      { x: g.time(0) + 2, y: g.level(0.25) },
      { x: g.time(0.25) + 2, y: g.level(0.25) },
      { x: g.time(0.5) + 2, y: g.level(0.25) },
    ],
  },
  {
    name: 'sound editor: the out-point handle dragged',
    spec: '07 §9.3; design note 6 of M8 §4',
    panel: 'source',
    command: 'sound.placement.set',
    points: (g) => [
      { x: g.time(2.5) - 1, y: g.level(0.25) },
      { x: g.time(2.25) - 1, y: g.level(0.25) },
      { x: g.time(2) - 1, y: g.level(0.25) },
    ],
  },
  {
    name: 'sound editor: the kept segment slid',
    spec: '07 §9.3; design note 6 of M8 §4',
    panel: 'source',
    command: 'sound.placement.set',
    setup: [['sound.placement.set', { placementId: P1, inPoint: 0.5, outPoint: 2 }]],
    points: (g) => [
      { x: g.time(1.25), y: g.level(0.25) },
      { x: g.time(1.125), y: g.level(0.25) },
      { x: g.time(1), y: g.level(0.25) },
    ],
  },
  {
    name: 'sound editor: a click on the envelope line adds a point',
    spec: '07 §9.5; design note 6 of M8 §4',
    panel: 'source',
    command: 'sound.envelope.point.add',
    points: (g) => [
      { x: g.time(1.25), y: g.level(1) + 1 },
      { x: g.time(1.25), y: g.level(1) + 1 },
    ],
  },
  {
    name: 'sound editor: an envelope point dragged',
    spec: '07 §9.5; design note 6 of M8 §4',
    panel: 'source',
    command: 'sound.envelope.point.move',
    setup: [['sound.envelope.point.add', { placementId: P1, time: 1, left: 0.5, right: 0.5 }]],
    points: (g) => [
      { x: g.time(1), y: g.level(0.5) },
      { x: g.time(1.125), y: g.level(0.6) },
      { x: g.time(1.25), y: g.level(0.7) },
    ],
  },
  {
    name: 'sound editor: an envelope point Shift-dragged keeps its time',
    spec: '07 §9.5; design note 6 of M8 §4',
    panel: 'source',
    command: 'sound.envelope.point.move',
    shift: true,
    setup: [['sound.envelope.point.add', { placementId: P1, time: 1, left: 0.5, right: 0.5 }]],
    points: (g) => [
      { x: g.time(1), y: g.level(0.5) },
      { x: g.time(1.125), y: g.level(0.4) },
      { x: g.time(1.25), y: g.level(0.3) },
    ],
  },
  {
    name: 'sound editor: an envelope point dragged out of the panel is removed',
    spec: '07 §9.5; design note 6 of M8 §4',
    panel: 'source',
    command: 'sound.envelope.point.remove',
    setup: [['sound.envelope.point.add', { placementId: P1, time: 1, left: 0.5, right: 0.5 }]],
    points: (g) => [
      { x: g.time(1), y: g.level(0.5) },
      { x: g.time(1), y: g.sourceHeight - 4 },
      { x: g.time(1), y: g.sourceHeight + 24 },
    ],
  },
  {
    name: 'sound editor: a placement at frame 1000 dragged, the axis following it',
    spec: '07 line 388; C81B-R1S-02',
    panel: 'element',
    command: 'sound.placement.move',
    scrolled: true,
    setup: [['sound.placement.move', { placementId: P1, startFrame: 1000 }]],
    points: (g) => [
      { x: g.frame(1003), y: g.barY },
      { x: g.frame(1004), y: g.barY },
      { x: g.frame(1006), y: g.barY },
    ],
  },
  {
    name: 'sound editor: a ruler click after a wheel turn sets that frame',
    spec: '07 line 388; C81B-R1S-02',
    panel: 'element',
    command: 'sound.editor.state.set',
    scrolled: true,
    wheel: -400,
    setup: [['sound.placement.move', { placementId: P1, startFrame: 200 }]],
    points: (g) => [
      { x: g.frame(120), y: g.rulerY },
      { x: g.frame(120), y: g.rulerY },
    ],
  },
  {
    name: 'sound editor: the in-point handle past the first view dragged, the axis following the segment',
    spec: '07 line 421; C81B-R1S-02',
    panel: 'source',
    command: 'sound.placement.set',
    scrolled: true,
    zoom: 100,
    setup: [['sound.placement.set', { placementId: P1, inPoint: 2, outPoint: 2.5 }]],
    points: (g) => [
      { x: g.time(2) + 2, y: g.level(0.25) },
      { x: g.time(2.1) + 2, y: g.level(0.25) },
      { x: g.time(2.2) + 2, y: g.level(0.25) },
    ],
  },
];

interface Sample {
  readonly type: string;
  readonly x: number;
  readonly y: number;
  readonly shift: boolean;
}
interface Sent {
  readonly command: string;
  readonly params: Json;
  readonly done: Promise<{ status: string; error?: { code: string } | null }>;
}

const sleep = (ms: number) =>
  new Promise<void>((r) => {
    setTimeout(r, ms);
  });

function el(id: string): HTMLElement | null {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  return e instanceof HTMLElement ? e : null;
}

/** Deep copy without what differs between two equal states reached two ways: the editor's id (a new one at each
 *  open) and revision numbers. */
function strip(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(strip);
  if (v && typeof v === 'object') {
    const out: Json = {};
    for (const [k, x] of Object.entries(v as Json)) {
      if (k === 'editorId' || k === 'rev' || k === 'documentRev' || k === 'revision') continue;
      out[k] = strip(x);
    }
    return out;
  }
  return v;
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(strip(a)) === JSON.stringify(strip(b));

export interface EditorCheckOptions {
  readonly external: boolean;
  readonly only: string | null;
  /** The external protocol's first index (after the Timeline's cases). */
  readonly firstIndex: number;
}

/** Runs the editor's cases; answers their report rows. */
export async function runSoundEditorCases(host: HostApi, options: EditorCheckOptions): Promise<Json[]> {
  const engine: EngineApi = host.engine;
  const run = async (command: string, params: Json): Promise<Json> => {
    const env = await engine.run(command, params).done;
    if (env.status !== 'ok')
      throw new Error(`${command}: ${env.error?.code ?? 'error'} ${env.error?.message ?? ''}`);
    return (env.result ?? {}) as Json;
  };
  const tolerate = async (command: string, params: Json) => {
    await engine.run(command, params).done.catch(() => undefined);
  };

  // The recorder: every gesture command the window sends while a case is recorded.
  let sent: Sent[] | null = null;
  const original = engine.run.bind(engine);
  (engine as { run: EngineApi['run'] }).run = (command, params, runOptions) => {
    const running = original(command, params, runOptions);
    if (sent && GESTURE.has(command))
      sent.push({
        command,
        params: params ?? {},
        done: running.done.then((e) => ({ status: e.status, error: e.error ?? null })),
      });
    return running;
  };

  /** The editor's state, its working copy and the document's history. */
  const read = async () => {
    const state = await run('sound.editor.state.get', {});
    const list = await run('sound.placement.list', { elementId: DIALOGUE });
    const history = await run('edit.history.get', { limit: 1000 });
    const entries = Array.isArray(history['entries']) ? (history['entries'] as Json[]) : [];
    return {
      state,
      list,
      history: { position: history['position'], labels: entries.map((e) => e['label']) },
    };
  };

  /** The case's start: the sample reopened, the editor open on Dialogue at the case's zoom, the setup run. */
  const start = async (c: EditorCase) => {
    await tolerate('sound.editor.close', { commit: false });
    await run('sound.editor.open', { elementId: DIALOGUE, placementId: P1 });
    // Docked in the right area at a known width, the whole window's height, so both canvases lie on the screen for
    // real input (where it opens first, its lower canvas lay below the window's client area; floated, it is a window
    // of its own).
    await run('window.panel.move', { panelId: 'soundEditor', area: 'right', position: 'tab', size: 760 });
    await run('window.panel.set', { panelId: 'soundEditor', visible: true, focus: true });
    await run('sound.editor.state.set', { zoom: c.zoom ?? ZOOM });
    for (const [command, params] of c.setup ?? []) await run(command, params);
  };

  /** Waits until the panel shows what the kernel holds (its canvases' value; a wait for a state, D-45). */
  const shown = async (panel: Panel) => {
    const s = await read();
    const want = shownKey(parseEditorState(s.state), parsePlacements(s.list) ?? []);
    for (let i = 0; i < 200; i++) {
      if (el(PANEL_ID[panel])?.dataset['ttValue'] === want) return;
      await sleep(50);
    }
    throw new Error(`the editor's panel does not show the kernel's state ${want}`);
  };

  const shared = window as unknown as { __ttTimingCheck?: Json };
  const rows: Json[] = [];
  try {
    for (const [i, c] of EDITOR_CASES.entries()) {
      if (options.only !== null && !c.name.includes(options.only)) continue;
      const index = options.firstIndex + i;
      const row: Json = { name: c.name, spec: c.spec, surface: `soundEditor.${c.panel}` };
      const samples: Sample[] = [];
      let canvas: HTMLElement | null = null;
      const listen = (e: Event) => {
        if (!(e instanceof PointerEvent) || !canvas) return;
        const b = canvas.getBoundingClientRect();
        samples.push({ type: e.type, x: e.clientX - b.left, y: e.clientY - b.top, shift: e.shiftKey });
      };
      try {
        await host.timingCheckReset();
        await sleep(300);
        await start(c);
        await shown(c.panel);
        canvas = el(PANEL_ID[c.panel]);
        if (!canvas) throw new Error(`no ${PANEL_ID[c.panel]}`);
        canvas.scrollIntoView({ block: 'nearest', inline: 'nearest' });
        if (c.wheel !== undefined) {
          const from = scrollOf(canvas);
          canvas.dispatchEvent(new WheelEvent('wheel', { deltaX: c.wheel, bubbles: true, cancelable: true }));
          for (let i = 0; i < 40 && scrollOf(canvas) === from; i++) await sleep(50);
        }
        // The axis settles where it follows to (a wait for a state, D-45).
        for (let i = 0; i < 40 && c.scrolled === true && scrollOf(canvas) === 0; i++) await sleep(50);
        await sleep(200);
        const box = canvas.getBoundingClientRect();
        const before = await read();
        const zoom = parseEditorState(before.state)?.zoom ?? ZOOM;
        const frameAxis = { zoom, scroll: scrollOf(el(PANEL_ID.element)) };
        const sourceCanvas = el(PANEL_ID.source);
        const sourceHeight = sourceCanvas
          ? Math.round(sourceCanvas.getBoundingClientRect().height)
          : SOURCE_HEIGHT;
        const sourceAxis = { zoom, scroll: scrollOf(sourceCanvas), height: sourceHeight };
        row['scroll'] = { frame: frameAxis.scroll, source: sourceAxis.scroll, sourceHeight };
        if (c.scrolled === true && scrollOf(canvas) === 0)
          throw new Error('the axis did not scroll to the content past its first view');
        const g: Geometry = {
          frame: (f) => frameLeft(frameAxis, f) + framePx(zoom) / 2,
          edge: (f) => frameLeft(frameAxis, f),
          barY: MID,
          rulerY: ELEMENT.ruler / 2,
          time: (t) => timeX(sourceAxis, t),
          level: (l) => levelY(sourceAxis, l),
          sourceHeight,
        };
        const points = c.points(g);
        const outside = points.slice(0, -1).filter((p) => p.x < 0 || p.x >= box.width);
        if (outside.length > 0)
          throw new Error(
            `the panel is ${String(Math.round(box.width))} px wide: the case's points ${JSON.stringify(outside)} lie outside it`,
          );
        // The press and the moves on the screen (the release of a point dragged out may lie past the canvas).
        const off = points
          .slice(0, -1)
          .filter(
            (p) =>
              box.top + p.y < 0 || box.top + p.y >= window.innerHeight || box.left + p.x >= window.innerWidth,
          );
        if (off.length > 0)
          throw new Error(
            `the canvas lies at ${JSON.stringify(box)} in a ${String(window.innerWidth)} x ${String(window.innerHeight)} window: the points ${JSON.stringify(off)} are off it`,
          );
        for (const t of ['pointerdown', 'pointermove', 'pointerup']) canvas.addEventListener(t, listen, true);
        const recorded: Sent[] = [];
        sent = recorded;
        const keys = c.shift ? ['shift'] : [];
        if (options.external) {
          shared.__ttTimingCheck = {
            index,
            name: c.name,
            points: points.map((p) => ({ x: box.left + p.x, y: box.top + p.y })),
            under: points.map((p) => {
              const hit = document.elementFromPoint(box.left + p.x, box.top + p.y);
              return hit instanceof HTMLElement ? (hit.dataset['ttId'] ?? hit.tagName) : null;
            }),
            modifiers: keys,
            escape: c.escape === true,
            done: index - 1,
          };
        } else {
          const target = canvas;
          const fire = (type: string, p: Point, buttons: number) => {
            target.dispatchEvent(
              new PointerEvent(type, {
                bubbles: true,
                cancelable: true,
                composed: true,
                clientX: box.left + p.x,
                clientY: box.top + p.y,
                button: 0,
                buttons,
                pointerId: 42,
                pointerType: 'mouse',
                isPrimary: true,
                shiftKey: c.shift === true,
              }),
            );
          };
          const [first, ...rest] = points;
          if (!first) throw new Error('no points');
          fire('pointerdown', first, 1);
          await sleep(60);
          for (const p of rest.slice(0, -1)) {
            fire('pointermove', p, 1);
            await sleep(60);
          }
          const last = rest[rest.length - 1] ?? first;
          if (c.escape) {
            fire('pointermove', last, 1);
            await sleep(60);
            window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
            await sleep(60);
          }
          fire('pointerup', last, 0);
        }
        // The release, then what it sent answered (bounded).
        const bound = options.external ? 20_000 : 10_000;
        const t0 = performance.now();
        while (!samples.some((s) => s.type === 'pointerup') && performance.now() - t0 < bound)
          await sleep(50);
        await sleep(300);
        const envelopes = await Promise.all(recorded.map((s) => s.done));
        const windowSent: Command[] = recorded.map((s) => [s.command, s.params] as unknown as Command);
        sent = null;
        for (const t of ['pointerdown', 'pointermove', 'pointerup'])
          canvas.removeEventListener(t, listen, true);
        const down = samples.find((s) => s.type === 'pointerdown');
        const up = [...samples].reverse().find((s) => s.type === 'pointerup');
        row['samples'] = samples.filter((s) => s.type !== 'pointermove');
        row['windowSent'] = windowSent;
        if (!down || !up) throw new Error('the canvas saw no press and release');
        await shown(c.panel);
        const windowState = await read();
        row['documentUntouched'] = same(before.history, windowState.history);
        if (c.escape) {
          row['unchanged'] = same(before, windowState);
          row['ok'] = windowSent.length === 0 && row['unchanged'] === true;
        } else {
          // 2: the planner on the samples, from the start's state.
          const list: readonly EditorPlacement[] = parsePlacements(before.list) ?? [];
          const st = parseEditorState(before.state);
          let planned: Command[] = [];
          if (c.panel === 'element') {
            const axis = frameAxis;
            planned = [
              ...elementDrag(axis, list, elementTarget(axis, list, down.x, down.y), down.x, up.x).commands,
            ];
          } else {
            const selected = list.find((p) => p.id === st?.selectedPlacementId);
            if (!selected) throw new Error('no placement selected at the start');
            const axis = sourceAxis;
            const target = sourceTarget(axis, selected, down.x, down.y);
            planned = [...sourceDrag(axis, selected, target, down, up, up.shift).commands];
          }
          row['planned'] = planned;
          row['planEqual'] = windowSent.length > 0 && same(windowSent, planned);
          row['hitsTheGesture'] = c.command === null || planned.some(([name]) => name === c.command);
          row['committed'] = envelopes.length > 0 && envelopes.every((e) => e.status === 'ok');
          // 3: the same commands run directly from the same start.
          await start(c);
          if (st)
            await run('sound.editor.state.set', {
              currentFrame: st.currentFrame,
              ...(st.selectedPlacementId ? { selectedPlacementId: st.selectedPlacementId } : {}),
            });
          for (const [name, params] of planned) await run(name, params);
          const directState = await read();
          row['stateEqual'] = same(windowState, directState);
          if (row['stateEqual'] !== true) row['difference'] = { window: windowState, direct: directState };
          row['ok'] =
            row['planEqual'] === true &&
            row['hitsTheGesture'] === true &&
            row['committed'] === true &&
            row['stateEqual'] === true &&
            row['documentUntouched'] === true;
        }
      } catch (e: unknown) {
        row['ok'] = false;
        row['error'] = e instanceof Error ? e.message : String(e);
        sent = null;
        if (canvas)
          for (const t of ['pointerdown', 'pointermove', 'pointerup'])
            canvas.removeEventListener(t, listen, true);
      }
      rows.push(row);
      if (options.external) shared.__ttTimingCheck = { ...(shared.__ttTimingCheck ?? {}), done: index };
    }
  } finally {
    (engine as { run: EngineApi['run'] }).run = original;
    await tolerate('sound.editor.close', { commit: false });
  }
  return rows;
}
