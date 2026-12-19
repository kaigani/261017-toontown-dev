// The parity gate, front-end half (M4 C4.3b; parity note 9, rulings D-25, D-30, D-31, D-35): PA1 (every actionable
// element of every rendered surface, conditional surfaces and states included, sends a command or is GUI-only for a
// listed reason) and PA4 (the manifest is the generator's output). `TT_PARITY_WRITE=1` (`pnpm parity:gen`) writes
// `parity.json` instead of comparing; the Rust half (`crates/executor/tests/common/parity_gate.rs`, run by
// `tests/c43/parity.rs`) checks PA2, PA3, the declared reads against the call sites found here, the window gestures and
// the kernel-derived sections.
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { COMMAND_INDEX } from '../ipc/generated/commands';
import {
  createScriptedHost,
  DEFAULT_LAYOUT,
  NO_PROJECT_STATE,
  ok,
  fail,
  type ScriptedHost,
} from '../test-support/scriptedHost';
import { CATEGORIES } from '../prefs/categories';
import { itemRef } from '../shell/toolbarItems';
import { callSitesOf, isProductFile, rustCallSites, tsCallSites } from '../test-support/callSites';
import timelineLayout from '../timeline/timeline-layout.json';
import menu from './menu.json';
import { collect, GUI_ONLY_REASONS, type Action } from './parity';

afterEach(cleanup);

// Vitest runs from `desktop/` (the jsdom environment has no file URL for this module).
const repo = `${process.cwd().split('\\').join('/')}/../`;
const here = `${repo}desktop/src/ui-bindings/`;
const readJson = (path: string): unknown => JSON.parse(readFileSync(`${repo}${path}`, 'utf8')) as unknown;

const KEYMAP = readJson('crates/executor/src/keymap-default.json') as {
  bindings: { commandId: string; keys: string; params?: unknown; context?: string; platforms?: string[] }[];
};
const TOOLBAR = readJson('crates/executor/src/toolbar-default.json') as string[];
const GESTURES = readJson('crates/executor/src/gesture-table.json') as {
  rows: { view: string; tool: string; commands: string[] }[];
};
const WINDOW_GESTURES = readJson('desktop/src/ui-bindings/window-gestures.json') as {
  rows: { id: string; surface: string; commands: string[] }[];
};
const TOOLS = [
  ...new Set(GESTURES.rows.filter((r) => r.view === 'drawing' && r.tool !== '*').map((r) => r.tool)),
];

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

const SESSIONS = {
  enabled: true,
  endpoint: 'http://127.0.0.1:47215/mcp',
  sessions: [{ sessionId: 's1', client: 'mcp', policy: 'assist' }],
};

/** A host whose answers show every conditional part of a surface: an agent connected, history entries, a recovery
 *  entry, keymap bindings that can clash. */
interface EffectSchema {
  readonly properties: Readonly<Record<string, { readonly default: unknown }>>;
}

const COLOUR_LIST = {
  palettes: [
    {
      id: 'pal_1',
      name: 'Main',
      hidden: false,
      styles: [
        { id: 'sty_day', name: 'Day' },
        { id: 'sty_night', name: 'Night' },
      ],
      swatchCount: 3,
    },
    {
      id: 'pal_2',
      name: 'Effects',
      hidden: false,
      styles: [{ id: 'sty_fx', name: 'Default' }],
      swatchCount: 0,
    },
  ],
  currentPaletteId: 'pal_1',
};
const COLOUR_PALETTE = {
  id: 'pal_1',
  name: 'Main',
  styles: COLOUR_LIST.palettes[0]?.styles ?? [],
  swatches: [
    {
      colourId: 'col_skin',
      name: 'Skin',
      kind: 'solid',
      deformable: false,
      values: { sty_day: { rgba: '#F2D3B4FF' } },
    },
    {
      colourId: 'col_sky',
      name: 'Sky',
      kind: 'linearGradient',
      deformable: false,
      values: {
        sty_day: {
          stops: [
            { position: 0, rgba: '#FFFFFFFF' },
            { position: 1, rgba: '#0000FFFF' },
          ],
        },
      },
    },
    {
      colourId: 'col_wood',
      name: 'Wood',
      kind: 'texture',
      deformable: false,
      values: { sty_day: { image: 'img_1', tile: true, width: 4, height: 4 } },
      thumbnail: 'iVBORw0KGgo=',
    },
  ],
  hidden: false,
};

function host(project: boolean): ScriptedHost {
  return createScriptedHost({
    'app.state.get': () => ok(project ? PROJECT_STATE : NO_PROJECT_STATE),
    // The rail with the Effect and Sound tools palettes beside the drawing tools (M7 C7.2b, design note 5 §3; M8 C8.1b,
    // design note 7), and the Effect
    // preview panel's tab beside the history's (M7 C7.3b, design note 7 §8).
    'workspace.get': () =>
      ok({
        ...DEFAULT_LAYOUT,
        docks: {
          ...DEFAULT_LAYOUT.docks,
          right: DEFAULT_LAYOUT.docks.right.map((d) =>
            d.current === 'history' ? { ...d, tabs: [...d.tabs, 'effectPreview'] } : d,
          ),
        },
        toolPalettes: [
          ...DEFAULT_LAYOUT.toolPalettes,
          { id: 'effectTools', visible: true, floating: false },
          { id: 'soundTools', visible: true, floating: false },
        ],
        mainToolbar: { visible: true, items: TOOLBAR },
        fullScreen: DEFAULT_LAYOUT,
      }),
    'tool.list': () => ok({ tools: TOOLS.map((toolId) => ({ toolId })), activeToolId: 'brush' }),
    'view.list': () => ok([{ viewId: 'cameraView', type: 'camera' }]),
    'agent.server.status': () => ok(SESSIONS),
    'agent.activity.list': () => ok([{ seq: 1, commandId: 'app.state.get', status: 'ok' }]),
    'edit.history.get': () =>
      project
        ? ok({
            entries: [{ index: 1, stepId: 'u-1', label: 'Rectangle Tool', source: 'user' }],
            position: 1,
            cleanPosition: 0,
            total: 1,
          })
        : fail('project.none', 'no project is open'),
    'project.recovery.list': () =>
      ok([{ recoveryId: 'r1', name: 'Walk', path: '/p/Walk.animpkg', savedAt: '2026-11-01T10:00:00Z' }]),
    // Two backups: the Open Backup dialog shows its Open buttons (C43B-R1-07: the answer is the array itself).
    'project.backup.list': () =>
      ok([
        { backupId: 'b1', savedAt: '2026-11-01T09:00:00Z', sizeBytes: 1000, documentRev: 3 },
        { backupId: 'b2', savedAt: '2026-11-01T10:00:00Z', sizeBytes: 1100, documentRev: 4 },
      ]),
    // Bindings that can clash in the shortcut editor; its dry run answers.
    'keymap.list': () =>
      ok([
        { commandId: 'project.save', keys: 'Primary+S', context: 'global', isDefault: true },
        { commandId: 'edit.undo', keys: 'Primary+Z', context: 'global', isDefault: true },
      ]),
    'keymap.set': () => ok({}),
    // The Help dialog's text.
    'ui.help.get': () => ok({ title: 'Help', text: 'History panel' }),
    // A job that never ends keeps its progress window open.
    'project.open': () => ok({ jobId: 'j1' }),
    'job.wait': () => new Promise(() => undefined),
    // A refusal shows its message box.
    'project.close': () => fail('project.busy', 'the project is busy'),
    // The Pen panel (M4 C4.4a): two brush pens and an eraser, the second brush pen current.
    'tool.pen.list': () =>
      ok({
        pens: [
          {
            penId: 'pen_1',
            name: 'Pen 1',
            type: 'brush',
            tipShape: 'round',
            minSize: 1,
            maxSize: 4,
            smoothness: 3,
            tipAngle: 0,
          },
          {
            penId: 'pen_2',
            name: 'Pen 2',
            type: 'brush',
            tipShape: 'flat',
            minSize: 2,
            maxSize: 8,
            smoothness: 5,
            tipAngle: 30,
          },
          {
            penId: 'pen_3',
            name: 'Eraser 1',
            type: 'eraser',
            tipShape: 'round',
            minSize: 4,
            maxSize: 12,
            smoothness: 0,
            tipAngle: 0,
          },
        ],
        currentBrushPenId: 'pen_2',
        currentEraserPenId: 'pen_3',
      }),
    'tool.active.get': () => ok({ toolId: 'brush' }),
    // The main toolbar's camera list (M4 C4.4a): two cameras, the first current.
    'anim.camera.list': () =>
      ok({
        cameras: [
          { id: 'cam_1', name: 'Camera', current: true },
          { id: 'cam_2', name: 'Wide', current: false },
        ],
      }),
    'anim.camera.current.get': () => ok({ cameraId: 'cam_1' }),
    // The Colour panel (M7 C7.1b, design note 3 §3): two palettes, the current one with a solid, a gradient and a texture.
    'colour.palette.list': () => ok(COLOUR_LIST),
    'colour.palette.get': () => ok(COLOUR_PALETTE),
    // The list queries (design note 3 §3.6): the swatches in the scene's style, the styles with their scenes, a use.
    'colour.swatch.list': () =>
      ok({
        paletteId: 'pal_1',
        styleId: 'sty_day',
        swatches: COLOUR_PALETTE.swatches.map((s, index) => ({
          colourId: s.colourId,
          name: s.name,
          kind: s.kind,
          index,
          deformable: s.deformable,
          value: s.values.sty_day,
        })),
      }),
    'colour.style.list': () =>
      ok({
        styles: [
          { id: 'sty_day', name: 'Day', index: 0, sceneIds: ['sc_1'] },
          { id: 'sty_night', name: 'Night', index: 1, sceneIds: [] },
        ],
      }),
    'colour.usage.list': (p) =>
      ok({
        uses: [{ colourId: p['colourId'], drawingId: 'dr_1', zones: 1, lines: 0, brushStrokes: 0, texts: 0 }],
        pens: [],
        total: 1,
      }),
    'colour.current.get': () =>
      ok({ paletteId: 'pal_1', colourId: 'col_skin', styleId: 'sty_day', swatch: null }),
    'colour.sceneStyles.get': () => ok({ sceneId: 'sc_1', styles: { pal_1: 'sty_day', pal_2: 'sty_fx' } }),
    'colour.missing.list': () =>
      ok({ missing: [{ colourId: 'col_gone', drawingIds: ['dr_1'], recoverable: true }] }),
    'colour.swatch.get': () =>
      ok({
        paletteId: 'pal_1',
        index: 0,
        swatch: COLOUR_PALETTE.swatches[0],
        resolved: { rgba: '#F2D3B4FF' },
      }),
    // The toolbar customisation sheet (M4 C4.4a): the main toolbar's items and the items it allows.
    'window.toolbar.list': () =>
      ok([
        {
          toolbarId: 'main',
          visible: true,
          items: ['project.save', 'separator', 'edit.undo'],
          allowedItems: ['project.save', 'edit.undo', 'edit.redo', 'separator', 'space'],
        },
      ]),
    // The Properties panel's Tool options page (M4 C4.4a): each tool's options, the drawing settings, gap closing.
    'tool.options.get': (p) => ok({ toolId: p['toolId'], options: TOOL_OPTIONS[String(p['toolId'])] ?? {} }),
    'tool.settings.get': () =>
      ok({ placeBehind: false, drawTopLayer: false, snapToContour: false, symmetry: { mode: 'none' } }),
    'colour.gapClosing.get': () => ok({ mode: 'off', tolerancesPx: { small: 3, medium: 8, large: 16 } }),
    // Preferences › Display, "Final pictures" (M7 C7.2b, design note 5 §5.4).
    'fx.renderer.options.get': () =>
      ok({
        values: {
          interactiveAntialiasing: false,
          overlayBuffering: true,
          finalHighQualityTextures: true,
          finalTextureCacheMB: 2048,
          previewCacheMB: 300,
        },
      }),
    'fx.renderer.capabilities.get': () => ok({ recommendedTextureCacheMB: 1024 }),
    // The Timeline (M5 C5.1b): a parent peg with a child, a collapsed parent, a clipping effect, a cell selection.
    'timeline.view.set': () => ok({ zoomLevel: 6, firstFrame: 1, lastFrame: 60 }),
    'timeline.rows.list': () => ok(TIMELINE_ROWS),
    'cell.selection.get': () =>
      ok({
        elementIds: ['el_bob'],
        from: 1,
        to: 4,
        rowsSelected: 0,
        currentElementId: 'el_bob',
        currentFrame: 1,
      }),
    'xsheet.exposures.get': () =>
      ok({
        columns: [{ elementId: 'el_bob', exposures: [{ drawing: '1', drawingId: 'dr_1', from: 1, to: 12 }] }],
      }),
    'element.get': () =>
      ok({ effectiveMarkerColour: '#FF8800FF', backgroundColour: null, note: 'redraw the hands' }),
    'timeline.transferOptions.get': () =>
      ok({
        options: {
          overwriteDrawings: false,
          exposure: true,
          autoExtend: false,
          updateColours: false,
          keyframeSubstitution: false,
          boundaryKeys: false,
          pegKeys: { motion: true, rotation: true, scale: true, pivot: true, velocity: true, skew: true },
        },
      }),
    'timeline.frameLabel.get': (p) =>
      ok({ labels: (Array.isArray(p['frames']) ? (p['frames'] as unknown[]) : []).map(String) }),
  });
}

/** The Timeline's rows as `timeline.rows.list` answers them (the parity host's scene). */
const TIMELINE_ROWS = (() => {
  const row = (r: Record<string, unknown>) => ({
    parentId: null,
    depth: 0,
    collapsed: false,
    visibleInScene: true,
    hiddenByParent: false,
    locked: false,
    bar: { start: 1, end: 24, loops: 1 },
    keyframes: [],
    childKeyframeFrames: [],
    ...r,
  });
  return {
    sceneId: 'sc_1',
    sceneLength: 24,
    currentFrame: 1,
    playbackRange: { mode: 'free', start: 1, end: 24 },
    rows: [
      row({
        elementId: 'el_peg',
        name: 'Bob-P',
        type: 'peg',
        keyframes: [{ frame: 1, channels: ['position'], segmentAfter: 'interpolated' }],
        childKeyframeFrames: [1],
      }),
      row({ elementId: 'el_bob', name: 'Bob', type: 'drawing', depth: 1, parentId: 'el_peg' }),
      row({ elementId: 'el_grp', name: 'Group', type: 'peg', collapsed: true, childKeyframeFrames: [5] }),
      row({ elementId: 'el_arm', name: 'Arm', type: 'drawing', depth: 1, parentId: 'el_grp' }),
      row({ elementId: 'el_clip', name: 'Clip', type: 'clipping', locked: true }),
      row({ elementId: 'el_rig', name: 'Rig', type: 'skeleton' }),
      row({ elementId: 'el_bone', name: 'Bone 1', type: 'bone', depth: 1, parentId: 'el_rig' }),
      row({ elementId: 'el_blur', name: 'Blur 1', type: 'blur' }),
      row({
        elementId: 'el_snow',
        name: 'Snow 1',
        type: 'particleNature',
        blocks: [
          { blockId: 'pb_1', type: 'snow', start: 1, end: 12 },
          { blockId: 'pb_2', type: 'rain', start: 13, end: 24 },
        ],
      }),
    ],
  };
})();

/** The tools' options as the kernel's defaults give them (`drawing.rs` `default_options`). */
const TOOL_OPTIONS: Record<string, Record<string, unknown>> = {
  select: { rectRule: 'inside' },
  pencil: { thicknessSource: 'penMax', thickness: null },
  polyline: { snap: true, snapRadius: 8, thicknessSource: 'penMax', thickness: null },
  // An outline set, so the Text panel offers to remove it.
  text: {
    font: null,
    size: 36,
    bold: false,
    italic: false,
    baseline: 'normal',
    kerning: 0,
    autoKern: true,
    align: 'left',
    leftMargin: 0,
    rightMargin: 0,
    indent: 0,
    lineSpacing: 0,
    outlineColourId: 'cl_1',
  },
};

function mount(h: ScriptedHost, floatPanel?: string, surface?: 'colourEditor') {
  render(
    <HostProvider api={createHostApi(h)}>
      <App {...(floatPanel ? { floatPanel } : {})} {...(surface ? { surface } : {})} />
    </HostProvider>,
  );
}

interface Surface {
  name: string;
  root: Element;
  /** The queries sent from the moment the surface was opened until it settled (C43B-R3S-01, ruling D-48). */
  reads: string[];
}

/** C43B-R3S-01 (ruling D-48): each query is attributed to the rendered surface that sends it. `mark` is called just
 *  before the action that opens a surface; the queries the host receives from then until the surface has settled are
 *  that surface's reads, a `useQuery` hook's included. */
let reading: { host: ScriptedHost; since: number } | null = null;
function mark(host: ScriptedHost): void {
  reading = { host, since: host.sent.length };
}
const isQueryCommand = (id: string) =>
  (COMMAND_INDEX as Record<string, { kind?: string } | undefined>)[id]?.kind === 'query';

const snapshot = (name: string, el: Element): Surface => {
  const sent = reading ? reading.host.sent.slice(reading.since) : [];
  const reads = [
    ...new Set(sent.filter((x) => !x.dryRun && isQueryCommand(x.command)).map((x) => x.command)),
  ].sort();
  return { name, root: el.cloneNode(true) as Element, reads };
};

/** The surface as rendered once the answers it asked for have arrived (a slow runner otherwise snapshots a loading
 *  state): pending promises and timers run first. */
async function settled(name: string, el: Element): Promise<Surface> {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  return snapshot(name, el);
}

/** Dialogs whose actions depend on a query's answer: what to wait for before collecting them. */
const LOADED_ACTIONS: Readonly<Record<string, { selector: string; count: number }>> = {
  'Open Backup': { selector: '[data-tt-command="project.backup.open"]', count: 2 },
};

/** Every surface and state the GUI can show (D-35), each with what opens it. */
async function surfaces(): Promise<Surface[]> {
  const out: Surface[] = [];
  // The start screen (no project), with a recovery entry.
  const start = host(false);
  mark(start);
  mount(start);
  out.push(await settled('startScreen', await screen.findByRole('dialog', { name: 'Start screen' })));
  cleanup();

  // The main window with a project: toolbars, tool palettes, the dock's panels (History with an entry) and view
  // chrome, the status bar with an agent connected.
  const h = host(true);
  mark(h);
  mount(h);
  await screen.findByRole('toolbar', { name: 'Main toolbar' });
  await screen.findByText('brush');
  await screen.findByText(/Agent: mcp/);
  out.push(await settled('main', document.body));

  // The agent popover open.
  mark(h);
  act(() => {
    fireEvent.click(screen.getByText(/Agent: mcp/));
  });
  out.push(await settled('agentPopover', await screen.findByRole('dialog', { name: 'Agent sessions' })));
  act(() => {
    fireEvent.click(screen.getByText(/Agent: mcp/));
  });

  // The progress window (C43B-R2-06): an agent session's running job opens it, with its Cancel.
  h.handlers['job.list'] = () =>
    ok([
      {
        jobId: 'job-7',
        commandId: 'render.range.run',
        state: 'running',
        progress: 0.25,
        message: 'Frame 3 of 12',
        session: 'agent:s1',
        cancellable: true,
      },
    ]);
  mark(h);
  act(() => {
    h.event('job.progress', { jobId: 'job-7' });
  });
  out.push(await settled('jobsWindow', await screen.findByRole('dialog', { name: 'Jobs' })));
  h.handlers['job.list'] = () => ok([]);
  act(() => {
    h.event('job.finished', { jobId: 'job-7' });
  });
  await waitFor(() => {
    expect(screen.queryByRole('dialog', { name: 'Jobs' })).toBeNull();
  });

  // The dock tab's context menu.
  const tab = document.querySelector('[data-tt-id^="tab."]');
  if (!tab) throw new Error('no dock tab rendered');
  mark(h);
  act(() => {
    fireEvent.contextMenu(tab);
  });
  const checklist = await screen.findByRole('menu');
  out.push(await settled('dockTabContextMenu', checklist));
  act(() => {
    fireEvent.keyDown(checklist, { key: 'Escape' });
  });

  // The views' context menus (M4 C4.4a, design note 1 §9): the Camera view's scene family while a scene tool runs (a new
  // session runs the scene tools, SI-148), then the Drawing family once a drawing tool is chosen (02 §4.4 line 293).
  const view = document.querySelector('[data-tt-id="cameraView.canvas"]');
  if (!view) throw new Error('no Camera view canvas rendered');
  for (const family of ['scene', 'drawing'] as const) {
    if (family === 'drawing') {
      act(() => {
        h.event('tool.active.changed', { toolId: 'brush' });
      });
    }
    mark(h);
    act(() => {
      fireEvent.contextMenu(view, { clientX: 40, clientY: 40 });
    });
    const menu = await waitFor(() => {
      const m = document.querySelector(`[data-tt-id="cameraView.${family}Menu"]`);
      if (!m) throw new Error(`no ${family} menu`);
      return m;
    });
    out.push(await settled(`viewContextMenu:${family}`, menu));
    act(() => {
      fireEvent.keyDown(menu, { key: 'Escape' });
    });
  }
  // M7 C7.1b (03 §8.7; design note 3 §6): with the Edit Texture tool active, the Drawing family's menu leads with Copy and
  // Paste Fill Mapping.
  h.handlers['tool.active.get'] = () => ok({ toolId: 'editTexture' });
  act(() => {
    h.event('tool.active.changed', { toolId: 'editTexture' });
  });
  // The canvas reads the active tool on the event; the menu is collected once that read has answered.
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  mark(h);
  act(() => {
    fireEvent.contextMenu(view, { clientX: 40, clientY: 40 });
  });
  const fillMenu = await waitFor(() => {
    const m = document.querySelector('[data-tt-id="cameraView.drawingMenu"]');
    if (!m?.querySelector('[data-tt-command="colour.fillMapping.get"]'))
      throw new Error('no Edit Texture menu');
    return m;
  });
  out.push(await settled('viewContextMenu:editTexture', fillMenu));
  act(() => {
    fireEvent.keyDown(fillMenu, { key: 'Escape' });
  });

  // The Timeline's context menus (M5 C5.1b; view note §5): a row's, the cells' and the ruler's, each with the dialogs
  // its items open (view note §7).
  const timelineMenus: [string, string, () => void, string[]][] = [
    // The toolbar's Add and its quick-add for an effect (04 line 226; ruling G-47 item 5).
    ...(['timeline.add', 'timeline.addEffect'] as const).map((id): [string, string, () => void, string[]] => [
      id === 'timeline.add' ? 'add' : 'addEffect',
      `${id}Menu`,
      () => {
        const b = document.querySelector(`[data-tt-id="${id}"]`);
        if (!b) throw new Error(`no ${id}`);
        fireEvent.click(b);
      },
      [],
    ]),
    [
      'row',
      'timeline.rowMenu',
      () => {
        const r = document.querySelector('[data-tt-id="timeline.row.el_peg"]');
        if (!r) throw new Error('no Timeline row rendered');
        fireEvent.contextMenu(r, { clientX: 40, clientY: 300 });
      },
      [
        'timeline.row.markerColour',
        'timeline.row.backgroundColour',
        // Rename opens the in-place editor, not a dialog (ruling E-50 item 1).
        'timeline.row.note',
        'timeline.row.changeStart',
        'timeline.row.changeDuration',
        'timeline.row.changeLoops',
      ],
    ],
    [
      'row:drawing',
      'timeline.rowMenu',
      () => {
        const r = document.querySelector('[data-tt-id="timeline.row.el_bob"]');
        if (!r) throw new Error('no Timeline row rendered');
        fireEvent.contextMenu(r, { clientX: 40, clientY: 300 });
      },
      [],
    ],
    ...(['skeleton:el_rig', 'bone:el_bone', 'blur:el_blur', 'particles:el_snow'] as const).map(
      (k): [string, string, () => void, string[]] => [
        `row:${k.split(':')[0]}`,
        'timeline.rowMenu',
        () => {
          const r = document.querySelector(`[data-tt-id="timeline.row.${k.split(':')[1]}"]`);
          if (!r) throw new Error('no Timeline row rendered');
          fireEvent.contextMenu(r, { clientX: 40, clientY: 300 });
        },
        [],
      ],
    ),
    [
      'cells',
      'timeline.cellMenu',
      () => {
        const t = document.querySelector('[data-tt-id="timeline.tracks"]');
        if (!t) throw new Error('no Timeline tracks rendered');
        fireEvent.contextMenu(t, { clientX: 40, clientY: 5 });
      },
      ['timeline.cell.extendChildren'],
    ],
    [
      'cells:particles',
      'timeline.cellMenu',
      () => {
        const t = document.querySelector('[data-tt-id="timeline.tracks"]');
        if (!t) throw new Error('no Timeline tracks rendered');
        // The particle effect's row: the eighth shown, for the one under the collapsed group is not.
        fireEvent.contextMenu(t, {
          clientX: 40,
          clientY: 7 * timelineLayout.rowHeight + 5,
        });
      },
      [],
    ],
    [
      'ruler',
      'timeline.rulerMenu',
      () => {
        const t = document.querySelector('[data-tt-id="timeline.ruler"]');
        if (!t) throw new Error('no Timeline ruler rendered');
        fireEvent.contextMenu(t, { clientX: 40, clientY: 5 });
      },
      ['timeline.ruler.currentFrame', 'timeline.ruler.rangeStart', 'timeline.ruler.rangeEnd'],
    ],
  ];
  for (const [name, menuId, open, dialogItems] of timelineMenus) {
    mark(h);
    act(open);
    const menu = await waitFor(() => {
      const m = document.querySelector(`[data-tt-id="${menuId}"]`);
      if (!m) throw new Error(`no Timeline ${name} menu`);
      return m;
    });
    out.push(await settled(`timelineContextMenu:${name}`, menu));
    act(() => {
      fireEvent.keyDown(menu, { key: 'Escape' });
    });
    for (const item of dialogItems) {
      act(open);
      const button = await waitFor(() => {
        const b = document.querySelector<HTMLElement>(`[data-tt-id="${menuId}.${item}"]`);
        if (!b || b.getAttribute('aria-disabled') === 'true') throw new Error(`${item} not enabled`);
        return b;
      });
      mark(h);
      act(() => {
        button.click();
      });
      const d = await screen.findByRole('dialog');
      out.push(await settled(`dialog:${d.getAttribute('aria-label') ?? item}`, d));
      act(() => {
        d.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
      });
      await waitFor(() => {
        expect(screen.queryByRole('dialog')).toBeNull();
      });
    }
  }

  // The transfer-options dialogs (04 §11.14): Paste Special and Cut Special in a cell context, the Timeline's Drag
  // Options.
  const transfer: [string, () => void][] = [
    [
      'Paste Special',
      () => {
        h.menu('edit.pasteSpecial', { context: 'timeline' });
      },
    ],
    [
      'Cut Special',
      () => {
        h.menu('edit.cutSpecial', { context: 'timeline' });
      },
    ],
    [
      'Drag and Drop Options',
      () => {
        document.querySelector<HTMLElement>('[data-tt-id="timeline.dragOptions"]')?.click();
      },
    ],
  ];
  for (const [title, open] of transfer) {
    mark(h);
    act(open);
    const d = await screen.findByRole('dialog', { name: title });
    await waitFor(() => {
      expect(d.querySelector('[data-tt-id="timelineTransfer.boundaryKeys"]')).not.toBeNull();
    });
    out.push(await settled(`dialog:${title}`, d));
    act(() => {
      d.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
    });
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  }

  // M6 C6.2b (05 §15; design note 10 §7): Paste Special with a copied keyframe on the clipboard.
  const clipBefore = h.handlers['edit.clipboard.get'];
  h.handlers['edit.clipboard.get'] = () =>
    ok({ kind: 'motionPoint', itemCount: 1, items: [{ channel: 'position', point: {}, values: {} }] });
  mark(h);
  act(() => {
    h.menu('edit.pasteSpecial', {});
  });
  const pointDialog = await screen.findByRole('dialog', { name: 'Paste Motion Point Properties' });
  out.push(await settled('dialog:Paste Motion Point Properties', pointDialog));
  act(() => {
    pointDialog.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
  });
  await waitFor(() => {
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  if (clipBefore) h.handlers['edit.clipboard.get'] = clipBefore;
  else delete h.handlers['edit.clipboard.get'];

  // M6 C6.2b (05 §15): Cut Special on a selected peg in the staging context, the channels keyed on it.
  const selectionBefore = h.handlers['edit.selection.get'];
  const keysBefore = h.handlers['anim.key.list'];
  h.handlers['edit.selection.get'] = () => ok({ context: 'staging', ids: ['el_peg'], kinds: ['element'] });
  h.handlers['anim.key.list'] = () => ok({ keys: [{ frame: 1, channels: ['position', 'rotation'] }] });
  // The scene tools chosen (the Camera view's clipboard commands act on the drawing with the drawing tools, SI-148).
  act(() => {
    h.event('anim.tool.changed', { tool: 'select' });
  });
  mark(h);
  act(() => {
    h.menu('edit.cutSpecial', {});
  });
  const channelDialog = await screen.findByRole('dialog', { name: 'Cut Channel Keys' });
  out.push(await settled('dialog:Cut Channel Keys', channelDialog));
  act(() => {
    channelDialog.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
  });
  await waitFor(() => {
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  if (selectionBefore) h.handlers['edit.selection.get'] = selectionBefore;
  else delete h.handlers['edit.selection.get'];
  if (keysBefore) h.handlers['anim.key.list'] = keysBefore;
  else delete h.handlers['anim.key.list'];

  // The confirmation sheet (M4 C4.4a, D-58): an agent's request asked in the app, two queued.
  const statusBefore = h.handlers['agent.server.status'];
  const pendingRequest = (n: number) => ({
    confirmationId: `cf_${String(n)}`,
    sessionId: 's1',
    commandId: 'agent.activity.export',
    summary: 'Overwrite the log',
    consequences: [{ kind: 'overwrite', path: '/w/log.jsonl' }],
    decision: null,
    inApp: true,
    expiresInMs: 300000,
  });
  h.handlers['agent.server.status'] = () =>
    ok({ ...SESSIONS, pendingConfirmations: [pendingRequest(1), pendingRequest(2)] });
  mark(h);
  act(() => {
    h.event('agent.confirmation.requested', { confirmationId: 'cf_1' });
  });
  out.push(await settled('confirmSheet', await screen.findByRole('dialog', { name: 'Agent confirmation' })));
  if (statusBefore) h.handlers['agent.server.status'] = statusBefore;
  else delete h.handlers['agent.server.status'];
  act(() => {
    h.event('shell.agentConfirmation', { confirmationId: 'cf_1', outcome: 'declined' });
  });
  await waitFor(() => {
    expect(screen.queryByRole('dialog', { name: 'Agent confirmation' })).toBeNull();
  });

  // The load report window (M4 C4.4a, design note 2 §7): an open with repairs and warnings.
  h.handlers['doc.loadReport.get'] = () =>
    ok({
      projectId: 'pr_1',
      path: '/p/Walk.animpkg',
      formatVersion: '1.0',
      migratedFrom: null,
      readOnly: false,
      repairedCount: 1,
      issues: [
        {
          issueId: 'is_1',
          code: 'ref.dangling',
          severity: 'warning',
          path: 'scene:"Intro"',
          message: 'A reference was cut.',
        },
      ],
    });
  mark(h);
  act(() => {
    h.event('project.opened', { projectId: 'pr_1' });
  });
  out.push(await settled('loadReport', await screen.findByRole('dialog', { name: 'Load report' })));
  act(() => {
    screen.getByRole('button', { name: 'Close' }).click();
  });

  // Each dialog the menus and events open.
  const dialogs: [string, string][] = [
    ['About Toontown', 'app.info.get'],
    ['Project Info', 'project.info.get'],
    ['Check Project', 'doc.validate'],
    ['Open Backup', 'project.backup.open'],
    ['New Project', 'project.create'],
    ['Project Properties', 'project.properties.set'],
    ['New Workspace', 'workspace.create'],
    ['Rename Workspace', 'workspace.rename'],
    ['Customize Toolbar', 'window.toolbar.items.set'],
  ];
  for (const [title, command] of dialogs) {
    mark(h);
    act(() => {
      h.menu(command, {});
    });
    const d = await screen.findByRole('dialog', { name: title });
    // A dialog whose actions arrive with its query's answer is collected once they are there (Open Backup's Open
    // buttons follow `project.backup.list`; a slow runner snapshotted the loading state).
    const loaded = LOADED_ACTIONS[title];
    if (loaded) {
      await waitFor(() => {
        expect(d.querySelectorAll(loaded.selector).length).toBe(loaded.count);
      });
    }
    out.push(await settled(`dialog:${title}`, d));
    act(() => {
      d.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
    });
  }
  // Help.
  mark(h);
  act(() => {
    h.event('shell.help', {});
  });
  const help = await screen.findByRole('dialog', { name: /Help|Documentation/ });
  out.push(await settled('dialog:Help', help));
  act(() => {
    help.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
  });
  // The tint dialogs (M7 C7.1b, design note 3 §5), opened by the kernel's notice.
  for (const [mode, title] of [
    ['offset', 'Tint Offset'],
    ['blend', 'Tint Blend'],
  ] as const) {
    mark(h);
    act(() => {
      h.event('shell.tintDialog', { open: true, mode, paletteId: 'pal_1', styleId: 'sty_day' });
    });
    const tint = await screen.findByRole('dialog', { name: title });
    out.push(await settled(`dialog:${title}`, tint));
    act(() => {
      tint.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
    });
    await waitFor(() => {
      if (screen.queryByRole('dialog', { name: title })) throw new Error(`${title} still open`);
    });
  }
  // A job's progress window (Cancel).
  mark(h);
  act(() => {
    h.menu('project.open', { path: '/p/Walk.animpkg' });
  });
  const progress = await screen.findByRole('dialog', { name: 'Opening project' });
  out.push(await settled('dialog:Opening project', progress));
  // A message box (a refused command).
  mark(h);
  act(() => {
    h.menu('project.close', {});
  });
  const message = await screen.findByRole('alertdialog');
  out.push(await settled('messageBox', message));

  // Preferences: every category, and the shortcut editor with a command selected and with a conflict. The dialog's
  // opening reads are its first category's.
  mark(h);
  act(() => {
    h.event('shell.preferences', { category: 'general' });
  });
  const prefs = await screen.findByRole('dialog', { name: 'Preferences' });
  for (const [k, c] of CATEGORIES.entries()) {
    if (k > 0) mark(h);
    act(() => {
      prefs.querySelector<HTMLElement>(`[data-tt-id="preferences.category.${c.id}"]`)?.click();
    });
    out.push(await settled(`preferences:${c.id}`, prefs));
  }
  act(() => {
    prefs.querySelector<HTMLElement>('[data-tt-id="preferences.category.keyboard"]')?.click();
  });
  const undo = await waitFor(() => {
    const el = prefs.querySelector<HTMLElement>('[data-tt-id="keymap.command.edit.undo"]');
    if (!el) throw new Error('no edit.undo in the shortcut editor');
    return el;
  });
  mark(h);
  act(() => {
    undo.click();
  });
  out.push(await settled('preferences:keyboard:details', prefs));
  const capture = prefs.querySelector<HTMLElement>('[data-tt-id="keymap.capture"]');
  if (!capture) throw new Error('no capture control');
  mark(h);
  act(() => {
    capture.click();
  });
  await act(async () => {
    fireEvent.keyDown(capture, { key: 's', code: 'KeyS', ctrlKey: true });
    await Promise.resolve();
  });
  await screen.findByText(/is bound to/);
  out.push(await settled('preferences:keyboard:conflict', prefs));
  cleanup();

  // A floating window.
  const floating = host(true);
  mark(floating);
  mount(floating, 'history');
  await screen.findByText('Rectangle Tool');
  out.push(await settled('float:history', document.body));
  cleanup();

  // The Activity panel in a floating window (M4 C4.4a, design note 2 §3): an entry selected (its Undo back and Copy
  // enabled), a connected session; then the session's scope checklist disclosed.
  const activity = host(true);
  activity.handlers['agent.activity.list'] = () =>
    ok([
      {
        seq: 1,
        time: '2026-11-18T10:00:00Z',
        sessionId: 's1',
        client: 'mcp',
        tool: 'run_command',
        commandId: 'draw.rectangle.add',
        params: {},
        status: 'ok',
        undoStepId: 'u-1',
        changedCount: 1,
        durationMs: 3,
      },
    ]);
  mark(activity);
  mount(activity, 'activity');
  const first = await waitFor(() => {
    const e = document.querySelector<HTMLElement>('[data-tt-id="activity.entry.1"]');
    if (!e) throw new Error('no activity entry');
    return e;
  });
  act(() => {
    first.click();
  });
  out.push(await settled('float:activity', document.body));
  mark(activity);
  act(() => {
    document.querySelector<HTMLElement>('[data-tt-id="activity.session.s1.scopes"]')?.click();
  });
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="activity.session.s1.scopes.ok"]'))
      throw new Error('no scope list');
  });
  out.push(await settled('float:activity:scopes', document.body));
  cleanup();

  // The Pen panel in a floating window (M4 C4.4a): the brush pens, the current one's settings, the advanced options.
  const pen = host(true);
  mark(pen);
  mount(pen, 'pen');
  await screen.findByText('Pen 2');
  out.push(await settled('float:pen', document.body));
  // Its in-place rename (a double click on a pen).
  mark(pen);
  act(() => {
    fireEvent.doubleClick(screen.getByText('Pen 2'));
  });
  await screen.findByRole('textbox', { name: 'Rename Pen 2' });
  out.push(await settled('float:pen:rename', document.body));
  cleanup();

  // The Properties panel in a floating window, its Tool options page for each kind of tool (M4 C4.4a).
  for (const tool of ['brush', 'eraser', 'select', 'pencil', 'polyline', 'paint']) {
    const props = host(true);
    props.handlers['tool.active.get'] = () => ok({ toolId: tool });
    mark(props);
    mount(props, 'properties');
    await screen.findByText('Draw on Top Layer');
    if (tool === 'brush') await screen.findByText('Pen 2');
    out.push(await settled(`float:properties:${tool}`, document.body));
    cleanup();
  }

  // The Contour Editor's Tool options page with one pencil line selected (M4 C4.4b; SI-196): its line properties.
  const contour = host(true);
  contour.handlers['tool.active.get'] = () => ok({ toolId: 'contourEditor' });
  contour.handlers['draw.selection.get'] = () =>
    ok({ drawingId: 'dr_1', selectedIds: ['st_1'], selectedPoints: [] });
  contour.handlers['draw.drawing.get'] = () =>
    ok({ drawingId: 'dr_1', nodes: [{ id: 'st_1', kind: 'pencil', lineStyle: { thickness: 3 } }] });
  mark(contour);
  mount(contour, 'properties');
  await screen.findByText('Invisible');
  out.push(await settled('float:properties:contourEditor', document.body));
  cleanup();

  // The Text panel as the defaults for new text, in a floating window (M4 C4.4a).
  const text = host(true);
  mark(text);
  mount(text, 'text');
  await screen.findByText('Defaults for new text');
  out.push(await settled('float:text', document.body));
  // Its second role (M4 C4.4b, design note 5 §6): formatting the text the Text tool highlights, the values the kernel's.
  mark(text);
  act(() => {
    text.event('shell.textEdit', {
      drawingId: 'dr_1',
      textId: 'nd_1',
      viewId: 'drawingView',
      anchor: 0,
      caret: 3,
      format: {
        font: 'sans-serif',
        size: 36,
        bold: null,
        italic: false,
        baseline: 'normal',
        kerning: 0,
        autoKern: true,
        colourId: null,
        align: 'left',
        leftMargin: 0,
        rightMargin: 0,
        indent: 0,
        lineSpacing: 0,
      },
    });
  });
  await screen.findByText('Selected text');
  out.push(await settled('float:text:selection', document.body));
  cleanup();

  // The Exposure Sheet in a floating window (M5 C5.2b): its toolbar and grid; then the in-cell editor that typing in
  // the current cell opens (E-54).
  const sheet = host(true);
  sheet.handlers['xsheet.lightTable.list'] = () =>
    ok({
      items: [
        {
          itemId: 'lt_1',
          elementId: 'el_bob',
          drawingId: 'dr_1',
          label: '1 in Bob',
          visible: true,
          placement: 'under',
        },
      ],
    });
  sheet.handlers['xsheet.exposures.get'] = () =>
    ok({
      sceneId: 'sc_1',
      rev: 1,
      sceneLength: 24,
      from: 1,
      to: 60,
      columns: [
        {
          elementId: 'el_bob',
          name: 'Bob',
          elementType: 'drawing',
          visible: true,
          exposures: [{ drawing: '1', drawingId: 'dr_1', from: 1, to: 12 }],
        },
        {
          elementId: 'el_img',
          name: 'Plate',
          elementType: 'image',
          visible: true,
          exposures: [{ drawing: 'bg', drawingId: 'dr_img', from: 1, to: 12 }],
        },
        {
          elementId: 'el_med',
          name: 'Clip',
          elementType: 'media',
          visible: true,
          exposures: [{ drawing: 'clip', drawingId: 'dr_med', from: 1, to: 12 }],
        },
        {
          elementId: 'el_snd',
          name: 'Voice',
          elementType: 'sound',
          visible: true,
          clips: [{ clipId: 'pl_1', file: 'voice.wav', from: 1, to: 12 }],
        },
      ],
    });
  mark(sheet);
  mount(sheet, 'xsheet');
  await screen.findByRole('toolbar', { name: 'Exposure Sheet toolbar' });
  out.push(await settled('float:xsheet', document.body));
  mark(sheet);
  const sheetBox = document.querySelector('[data-tt-id="xsheet"]');
  if (sheetBox) fireEvent.keyDown(sheetBox, { key: '2' });
  await screen.findByRole('textbox', { name: 'Drawing name' });
  out.push(await settled('float:xsheet:editor', document.body));
  act(() => {
    const ed = document.querySelector('[data-tt-id="xsheet.cellEditor"]');
    if (ed) fireEvent.keyDown(ed, { key: 'Escape' });
  });
  // The sheet's context menus (04 §12.8; M5 C5.2b): the cells of each column type (the columns are 80 px wide from
  // x = 0), a column header, the grid's empty area; then the dialogs their items open.
  const grid = () => {
    const g = document.querySelector('[data-tt-id="xsheet.grid"]');
    if (!g) throw new Error('no sheet grid rendered');
    return g;
  };
  const header = () => {
    const g = document.querySelector('[data-tt-id="xsheet.header.el_bob"]');
    if (!g) throw new Error('no sheet header rendered');
    return g;
  };
  const sheetMenus: [string, string, () => void, string[]][] = [
    [
      'drawingCells',
      'xsheet.cellMenu',
      () => {
        fireEvent.contextMenu(grid(), { clientX: 10, clientY: 5 });
      },
      [
        'xsheet.cell.exposureN',
        'xsheet.cell.extend',
        'xsheet.cell.insertCells',
        'xsheet.cell.cycle',
        'xsheet.cell.columnate',
        'xsheet.cell.renameDrawing',
        'xsheet.cell.note',
      ],
    ],
    [
      'imageCells',
      'xsheet.cellMenu',
      () => {
        fireEvent.contextMenu(grid(), { clientX: 90, clientY: 5 });
      },
      [],
    ],
    [
      'mediaCells',
      'xsheet.cellMenu',
      () => {
        fireEvent.contextMenu(grid(), { clientX: 170, clientY: 5 });
      },
      [],
    ],
    [
      'soundCells',
      'xsheet.cellMenu',
      () => {
        fireEvent.contextMenu(grid(), { clientX: 250, clientY: 5 });
      },
      [],
    ],
    [
      'header',
      'xsheet.headerMenu',
      () => {
        fireEvent.contextMenu(header(), { clientX: 10, clientY: 5 });
      },
      ['xsheet.header.note', 'xsheet.header.markerColour'],
    ],
    [
      'emptyArea',
      'xsheet.gridMenu',
      () => {
        fireEvent.contextMenu(grid(), { clientX: 600, clientY: 5 });
      },
      [],
    ],
  ];
  for (const [name, menuId, open, dialogItems] of sheetMenus) {
    mark(sheet);
    act(open);
    const menu = await waitFor(() => {
      const m = document.querySelector(`[data-tt-id="${menuId}"]`);
      if (!m) throw new Error(`no sheet ${name} menu`);
      return m;
    });
    out.push(await settled(`xsheetContextMenu:${name}`, menu));
    act(() => {
      fireEvent.keyDown(menu, { key: 'Escape' });
    });
    await waitFor(() => {
      expect(document.querySelector(`[data-tt-id="${menuId}"]`)).toBeNull();
    });
    for (const item of dialogItems) {
      act(open);
      const button = await waitFor(() => {
        const b = document.querySelector<HTMLElement>(`[data-tt-id="${menuId}.${item}"]`);
        if (!b || b.getAttribute('aria-disabled') === 'true') throw new Error(`${item} not enabled`);
        return b;
      });
      mark(sheet);
      act(() => {
        button.click();
      });
      const d = await screen.findByRole('dialog');
      out.push(await settled(`dialog:${d.getAttribute('aria-label') ?? item}`, d));
      act(() => {
        d.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
      });
      await waitFor(() => {
        expect(screen.queryByRole('dialog')).toBeNull();
      });
    }
  }

  // The static light table panel (04 §15; E-57) shown in the sheet with one item: the panel, its item context and its
  // empty-panel context.
  mark(sheet);
  act(() => {
    sheet.event('shell.xsheetView', {
      thumbnails: false,
      exposureText: false,
      elementNames: false,
      notes: true,
      elementList: true,
      lightTable: true,
      toolbar: true,
      columnWidths: {},
    });
  });
  const ltItem = await waitFor(() => {
    const i = document.querySelector('[data-tt-id="xsheet.lightTable.lt_1"]');
    if (!i) throw new Error('no light-table item rendered');
    return i;
  });
  out.push(await settled('float:xsheet:lightTable', document.body));
  for (const [name, menuId, target] of [
    ['item', 'xsheet.lightTableItemMenu', () => ltItem],
    [
      'panel',
      'xsheet.lightTablePanelMenu',
      () => document.querySelector('[data-tt-id="xsheet.lightTable"]') ?? ltItem,
    ],
  ] as const) {
    mark(sheet);
    act(() => {
      fireEvent.contextMenu(target(), { clientX: 10, clientY: 5 });
    });
    const m = await waitFor(() => {
      const x = document.querySelector(`[data-tt-id="${menuId}"]`);
      if (!x) throw new Error(`no light-table ${name} menu`);
      return x;
    });
    out.push(await settled(`xsheetLightTableMenu:${name}`, m));
    act(() => {
      fireEvent.keyDown(m, { key: 'Escape' });
    });
  }
  cleanup();

  // The Properties panel's Drawing page, the drawing inspector (M4 C4.4a): the current element's drawing at frame 1.
  const inspector = host(true);
  inspector.handlers['app.state.get'] = () =>
    ok({ ...PROJECT_STATE, element: { id: 'el_1', name: 'Bob', type: 'drawing' } });
  inspector.handlers['element.drawing.list'] = () =>
    ok({
      drawings: [
        { id: 'dr_1', name: '1', exposures: [{ from: 1, to: 12 }] },
        { id: 'dr_2', name: '2', exposures: [{ from: 13, to: 24 }] },
      ],
    });
  inspector.handlers['draw.drawing.render'] = () =>
    ok({ png: 'iVBORw0KGgo=', width: 160, height: 90, drawingToPixel: [1, 0, 0, 1, 0, 0] });
  inspector.handlers['prefs.get'] = () => ok({ values: { 'drawing.inspectorPreview': true } });
  mount(inspector, 'properties');
  await screen.findByText('Draw on Top Layer');
  mark(inspector);
  act(() => {
    fireEvent.click(screen.getByRole('tab', { name: 'Drawing' }));
  });
  await screen.findByText('Show preview');
  out.push(await settled('float:properties:drawing', document.body));
  cleanup();

  // The Cells window (M5 C5.2b; 04 §6.2; E-58): the selected cells of Bob, its bank of three drawings.
  const cellsHost = host(true);
  cellsHost.handlers['element.get'] = () => ok({ id: 'el_bob', name: 'Bob', elementType: 'drawing' });
  cellsHost.handlers['element.drawing.list'] = () =>
    ok({
      drawings: [
        { id: 'dr_1', name: '1' },
        { id: 'dr_2', name: '2' },
        { id: 'dr_3', name: '3' },
      ],
    });
  cellsHost.handlers['xsheet.exposures.get'] = () =>
    ok({
      sceneId: 'sc_1',
      rev: 1,
      sceneLength: 24,
      from: 1,
      to: 1,
      columns: [
        {
          elementId: 'el_bob',
          name: 'Bob',
          elementType: 'drawing',
          visible: true,
          exposures: [{ drawing: '1', drawingId: 'dr_1', from: 1, to: 12 }],
        },
      ],
    });
  mark(cellsHost);
  mount(cellsHost, 'cells');
  await waitFor(() => {
    const s = document.querySelector('[data-tt-id="cells.slider"]');
    if (!(s instanceof HTMLInputElement) || s.disabled) throw new Error('the Cells slider is not enabled');
  });
  out.push(await settled('float:cells', document.body));
  cleanup();

  // The Properties panel's Element page (M5 C5.2b; 04 §6.1, §6.3; E-59): the Element panel on a drawing element, then
  // the Peg panel on a peg with motion keys.
  for (const [surface, elementId, facts] of [
    [
      'float:properties:element',
      'el_bob',
      {
        id: 'el_bob',
        name: 'Bob',
        elementType: 'drawing',
        start: 1,
        duration: 12,
        loops: 1,
        role: 'normal',
        deformable: false,
      },
    ],
    [
      'float:properties:peg',
      'el_peg',
      {
        id: 'el_peg',
        name: 'Bob-P',
        elementType: 'peg',
        start: 1,
        duration: 48,
        loops: 1,
        role: 'normal',
        deformable: false,
      },
    ],
  ] as const) {
    const props = host(true);
    props.handlers['cell.selection.get'] = () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: elementId, currentFrame: 5 });
    props.handlers['element.get'] = () => ok(facts);
    props.handlers['anim.key.list'] = () =>
      ok({ keys: [{ frame: 1, channels: ['position'], constant: [] }] });
    // The transform fields (M6 C6.1b): the node's static values and options, and its animated values (F-5's hint).
    const isPeg = facts.elementType === 'peg';
    props.handlers['anim.node.get'] = () =>
      ok({
        id: elementId,
        kind: facts.elementType,
        static: {
          position: { x: 1, y: -2, z: 0 },
          rotation: 0,
          skew: 0,
          scale: { x: 1, y: 1 },
          ...(isPeg
            ? { pivot: { x: 0, y: 0 } }
            : { rotationPivot: { x: 0, y: 0 }, scalePivot: { x: 0, y: 0 } }),
        },
        options: isPeg
          ? {
              keepProportions: false,
              orientToPath: false,
              pivotAppliesTo: 'rotation',
              useChildDrawingPivot: false,
            }
          : { keepProportions: false, orientToPath: false, rotateAboutPivot: false },
        channels: [],
        loop: { loops: 1, loopType: null, positionLoop: null, cycleLength: null },
        parentId: null,
        childIds: [],
      });
    props.handlers['anim.evaluate'] = () =>
      ok({
        frames: [
          {
            frame: 5,
            nodes: [
              {
                id: elementId,
                kind: facts.elementType,
                localFrame: 5,
                animated: {
                  position: { x: isPeg ? 0.5 : 0, y: 0, z: 0 },
                  rotation: 0,
                  scale: { x: 1, y: 1 },
                  skew: 0,
                  pivot: { x: 0, y: 0 },
                  velocity: 0,
                  orientAngle: 0,
                },
              },
            ],
          },
        ],
      });
    mount(props, 'properties');
    await screen.findByText('Draw on Top Layer');
    mark(props);
    act(() => {
      fireEvent.click(screen.getByRole('tab', { name: 'Element' }));
    });
    await screen.findByText('Duration');
    await screen.findByText('Transformation');
    out.push(await settled(surface, document.body));
    cleanup();
  }

  // M6 C6.2b (design note 10 §3-§5): the function editor panel on a rotation channel with its second key selected (the
  // plot, the values panel, the tools); the camera page; the motion point page with a keyframe selected.
  const plotAnswer = {
    nodeId: 'el_bob',
    channel: 'rotation',
    projection: '',
    staticOffset: 0,
    frames: [0, 40],
    values: [-10, 10],
    width: 400,
    height: 200,
    curve: Array.from({ length: 401 }, (_, x) => 100 - x / 8),
    keys: [
      { id: 'ch_r/k1', frame: 4, value: 0, at: [40, 100], constant: false },
      { id: 'ch_r/k2', frame: 20, value: 5, at: [200, 50], constant: false },
    ],
    controlPoints: [],
    currentFrame: { frame: 12, x: 120 },
    rulers: { frames: [{ frame: 0, x: 0, label: '0' }], values: [{ value: 0, y: 100, label: '0°' }] },
  };
  const editor = host(true);
  editor.handlers['anim.functionEditor.get'] = () =>
    ok({
      nodeId: 'el_bob',
      channel: 'rotation',
      projection: '',
      selectedFrames: [20],
      syncFrame: false,
      view: { grid: true, zoomX: 1, zoomY: 1, showPanel: true, showToolbars: true, panelSide: 'left' },
    });
  editor.handlers['anim.function.list'] = () =>
    ok({
      channels: [
        { channel: 'position', curveType: null, keyCount: 2, allowedCurveTypes: [] },
        {
          channel: 'rotation',
          curveType: 'spline',
          keyCount: 2,
          allowedCurveTypes: ['spline', 'interpolation', 'velocityBased'],
        },
      ],
    });
  editor.handlers['anim.function.get'] = () =>
    ok({
      nodeId: 'el_bob',
      channel: 'rotation',
      curveType: 'spline',
      keys: [
        {
          frame: 4,
          value: 0,
          constantSegment: false,
          handleMode: 'smooth',
          left: { dt: -4, dv: 0 },
          right: { dt: 4, dv: 0 },
        },
        {
          frame: 20,
          value: 5,
          constantSegment: false,
          handleMode: 'smooth',
          left: { dt: -4, dv: 0 },
          right: { dt: 4, dv: 0 },
        },
      ],
    });
  editor.handlers['function_plot'] = () => plotAnswer;
  mark(editor);
  mount(editor, 'functionEditor');
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="functionEditor.value"]'))
      throw new Error('no values panel yet');
  });
  out.push(await settled('float:functionEditor', document.body));
  cleanup();

  // The C6.2b fix round (F-99 items 3, 7): a path projection with a control point selected (its value field, Lock in
  // time).
  const projection = host(true);
  projection.handlers['anim.functionEditor.get'] = () =>
    ok({
      nodeId: 'el_bob',
      channel: 'position',
      projection: 'x',
      selectedFrames: [],
      syncFrame: false,
      view: { grid: true, zoomX: 1, zoomY: 1, showPanel: true, showToolbars: true, panelSide: 'left' },
    });
  projection.handlers['anim.function.list'] = () =>
    ok({ channels: [{ channel: 'position', curveType: null, keyCount: 2, allowedCurveTypes: [] }] });
  projection.handlers['function_plot'] = () => ({
    ...plotAnswer,
    channel: 'position',
    projection: 'x',
    controlPoints: [{ id: 'ch_p/mp_c', frame: 12, value: 1, at: [120, 80], selected: true }],
  });
  mark(projection);
  mount(projection, 'functionEditor');
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="functionEditor.pointValue"]'))
      throw new Error('no control point value yet');
  });
  out.push(await settled('float:functionEditor:path', document.body));
  cleanup();

  // Round 2's fix round (F-104 item 1): the pivot path shown, with its Pivot X / Pivot Y selector.
  const pivot = host(true);
  pivot.handlers['anim.functionEditor.get'] = () =>
    ok({
      nodeId: 'el_bob',
      channel: 'pivot.x',
      projection: '',
      selectedFrames: [],
      syncFrame: false,
      view: { grid: true, zoomX: 1, zoomY: 1, showPanel: true, showToolbars: true, panelSide: 'left' },
    });
  pivot.handlers['anim.function.list'] = () =>
    ok({
      channels: ['pivot.x', 'pivot.y'].map((channel) => ({
        channel,
        curveType: 'interpolation',
        keyCount: 2,
        allowedCurveTypes: ['spline', 'interpolation'],
      })),
    });
  pivot.handlers['function_plot'] = () => ({ ...plotAnswer, channel: 'pivot.x' });
  mark(pivot);
  mount(pivot, 'functionEditor');
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="functionEditor.pivotProjection"]'))
      throw new Error('no pivot projection yet');
  });
  out.push(await settled('float:functionEditor:pivot', document.body));
  cleanup();

  const camera = host(true);
  camera.handlers['cell.selection.get'] = () =>
    ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_cam', currentFrame: 5 });
  camera.handlers['element.get'] = () =>
    ok({
      id: 'el_cam',
      name: 'Camera',
      elementType: 'camera',
      start: 1,
      duration: 48,
      loops: 1,
      role: 'normal',
    });
  camera.handlers['anim.camera.get'] = () =>
    ok({
      id: 'el_cam',
      position: { x: 0, y: 0, z: 16 },
      roll: 0,
      fovMode: 'static',
      fov: 41.1121,
      resolution: { w: 1920, h: 1080 },
    });
  mount(camera, 'properties');
  await screen.findByText('Draw on Top Layer');
  mark(camera);
  act(() => {
    fireEvent.click(screen.getByRole('tab', { name: 'Element' }));
  });
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="properties.camera.roll"]'))
      throw new Error('no camera page yet');
  });
  out.push(await settled('float:properties:camera', document.body));
  cleanup();

  // The sound panel (07 §5; M8 C8.1b, design note 5 section 7).
  const sound = host(true);
  sound.handlers['cell.selection.get'] = () =>
    ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_snd', currentFrame: 5 });
  sound.handlers['element.get'] = () =>
    ok({
      id: 'el_snd',
      name: 'Dialogue',
      elementType: 'sound',
      start: 1,
      duration: 8,
      loops: 1,
      role: 'normal',
    });
  mount(sound, 'properties');
  await screen.findByText('Draw on Top Layer');
  mark(sound);
  act(() => {
    fireEvent.click(screen.getByRole('tab', { name: 'Element' }));
  });
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="properties.sound.edit"]')) throw new Error('no sound page yet');
  });
  out.push(await settled('float:properties:sound', document.body));
  cleanup();

  // The sound element editor, open on Dialogue with its placement selected (07 §9; M8 C8.1b, design note 6).
  const soundEd = host(true);
  soundEd.handlers['cell.selection.get'] = () =>
    ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_snd', currentFrame: 1 });
  soundEd.handlers['sound.editor.state.get'] = () =>
    ok({
      open: true,
      elementId: 'el_snd',
      selectedPlacementId: 'pl_1',
      currentFrame: 3,
      zoom: 50,
      scrubbing: false,
      loop: false,
      dirty: false,
    });
  soundEd.handlers['sound.placement.list'] = () =>
    ok({
      placements: [
        {
          placementId: 'pl_1',
          elementId: 'el_snd',
          assetName: 'line1.wav',
          startFrame: 1,
          stopFrame: 8,
          naturalEndFrame: 60,
          inPoint: 0,
          outPoint: 2.5,
          loops: 1,
          volume: 0,
          envelope: [],
          hasLipSync: false,
          missing: false,
        },
      ],
      streamed: false,
    });
  soundEd.handlers['element.get'] = () => ok({ id: 'el_snd', name: 'Dialogue', elementType: 'sound' });
  mark(soundEd);
  mount(soundEd, 'soundEditor');
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="soundEditor.ok"]')) throw new Error('no sound editor yet');
  });
  out.push(await settled('float:soundEditor:open', document.body));
  // Its current-sound panel's context menu (07 §9.5): the fade presets and Remove Envelope.
  const sourcePanel = document.querySelector('[data-tt-id="soundEditor.sourcePanel"]');
  if (!sourcePanel) throw new Error('no current-sound panel rendered');
  fireEvent.contextMenu(sourcePanel, { clientX: 40, clientY: 20 });
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="soundEditor.contextMenu.soundEditor.fadeIn"]'))
      throw new Error('no sound menu yet');
  });
  out.push(await settled('float:soundEditor:menu', document.body));
  cleanup();

  // The bone and skeleton pages (05 §13.5, §13.6; M6 C6.3b, design note 13 §5).
  const BONE_ELEMENT = { start: 1, duration: 24, loops: 1, role: 'normal' };
  const RIG = {
    skeletonId: 'el_rig',
    boneGroupId: 'el_bones',
    skinGroupId: 'el_skin',
    skinIds: [],
    boneColour: null,
    showTrack: false,
    showRoot: true,
    showBones: true,
    showInfluence: false,
    vectorQuality: 'medium',
    deformationEnabled: true,
    bones: [
      {
        id: 'el_arm',
        name: 'Arm',
        parentBoneId: null,
        rest: { x: 0, y: 0, rotation: 0, length: 2 },
        current: { x: 0, y: 0, rotation: 30, length: 2 },
        influence: {
          type: 'region',
          lengthRadius: 0,
          widthRadius: 0,
          region: [
            { x: 0, y: 0 },
            { x: 1, y: 0 },
            { x: 0, y: 1 },
          ],
        },
      },
    ],
  };
  for (const [current, elementType, surface, field] of [
    ['el_arm', 'bone', 'float:properties:bone', 'properties.bone.rotation'],
    ['el_rig', 'skeleton', 'float:properties:skeleton', 'properties.skeleton.vectorQuality'],
  ] as const) {
    const rig = host(true);
    rig.handlers['cell.selection.get'] = () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: current, currentFrame: 5 });
    rig.handlers['element.get'] = () => ok({ ...BONE_ELEMENT, id: current, name: current, elementType });
    rig.handlers['anim.skeleton.get'] = () => ok(RIG);
    rig.handlers['anim.tool.get'] = () => ok({ tool: 'select' });
    mount(rig, 'properties');
    await screen.findByText('Draw on Top Layer');
    mark(rig);
    act(() => {
      fireEvent.click(screen.getByRole('tab', { name: 'Element' }));
    });
    await waitFor(() => {
      if (!document.querySelector(`[data-tt-id="${field}"]`)) throw new Error(`no ${elementType} page yet`);
    });
    out.push(await settled(surface, document.body));
    cleanup();
  }

  const point = host(true);
  point.handlers['motion_points'] = () => ({
    points: [
      {
        id: 'ch_p/mp_k',
        nodeId: 'el_peg',
        nodeName: 'Bob-P',
        kind: 'key',
        frame: 6,
        x: 1,
        y: 0,
        z: 0,
        tension: 0,
        continuity: 0,
        bias: 0,
        constantSegment: false,
        atFrame: { rotation: 0, scale: { x: 1, y: 1 }, pivot: { x: 0, y: 0 } },
      },
    ],
  });
  mount(point, 'properties');
  await screen.findByText('Draw on Top Layer');
  mark(point);
  act(() => {
    fireEvent.click(screen.getByRole('tab', { name: 'Motion point' }));
  });
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="properties.motionPoint.tension"]'))
      throw new Error('no point page');
  });
  out.push(await settled('float:properties:motionPoint', document.body));
  cleanup();

  // M6 C6.2b (05 §14.2; design note 10 §6): the Motion recording panel, the Record tool's options.
  const recording = host(true);
  recording.handlers['anim.record.options.get'] = () =>
    ok({ captureSpeed: 1, smoothness: 50, autoExtendExposure: true });
  mark(recording);
  mount(recording, 'motionRecording');
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="motionRecording.captureSpeed"]'))
      throw new Error('no recording options yet');
  });
  out.push(await settled('float:motionRecording', document.body));
  cleanup();

  // M7 C7.2b (design note 5 §5): an effect's page for each type, with the kernel's own facts of the type, and under Shake
  // the presets with their two menus and the dialogs that ask for a name.
  const effectTypes = (
    readJson('desktop/src/test-support/effect-types.json') as {
      types: {
        type: string;
        paramsSchema: EffectSchema;
        particleTypes?: { type: string; paramsSchema: EffectSchema; spriteSets: string[] }[];
      }[];
    }
  ).types;
  for (const type of ['colourTransform', 'clipping', 'dropShadow', 'blur', 'shake']) {
    const facts = effectTypes.find((t) => t.type === type);
    if (!facts) throw new Error(`no facts of ${type}`);
    const values = Object.fromEntries(
      Object.entries(facts.paramsSchema.properties).map(([name, p]) => [name, p.default]),
    );
    const fx = host(true);
    fx.handlers['cell.selection.get'] = () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_fx', currentFrame: 1 });
    fx.handlers['element.get'] = () =>
      ok({ ...BONE_ELEMENT, id: 'el_fx', name: 'Fx', elementType: type, start: 1, duration: 24, loops: 1 });
    fx.handlers['playback.state.get'] = () => ok({ playing: false });
    fx.handlers['fx.types.get'] = () => ok(facts);
    fx.handlers['fx.get'] = () =>
      ok({
        id: 'el_fx',
        type,
        startFrame: 1,
        duration: 24,
        loops: 1,
        animated: false,
        dynamic: {},
        slots: type === 'clipping' ? [{ slot: 'mask', elementId: 'el_m', childIds: ['el_bob'] }] : [],
      });
    const transform = { xAxis: { x: 1, y: 0 }, yAxis: { x: 0, y: 1 }, origin: { x: 0, y: 0 } };
    fx.handlers['fx.params.get'] = () =>
      ok({
        values: { ...values, ...(type === 'dropShadow' ? { transform } : {}) },
        isKeyframe: false,
        derived: {},
      });
    fx.handlers['fx.preset.list'] = () =>
      ok({
        presets: [
          {
            id: 'user.1',
            name: 'Mine',
            effectType: type,
            source: 'user',
            particleType: null,
            variant: null,
            tags: [],
          },
        ],
      });
    fx.handlers['fx.preset.get'] = () => ok({ thumbnail: 'iVBORw0KGgo=' });
    mount(fx, 'properties');
    await screen.findByText('Draw on Top Layer');
    mark(fx);
    act(() => {
      fireEvent.click(screen.getByRole('tab', { name: 'Element' }));
    });
    await waitFor(() => {
      if (!document.querySelector('[data-tt-id="properties.effect"]')) throw new Error(`no ${type} page yet`);
    });
    if (type === 'shake')
      await waitFor(() => {
        if (!document.querySelector('[data-tt-id="properties.effect.presets.user.1"] img'))
          throw new Error('no preset picture yet');
      });
    out.push(await settled(`float:properties:${type}`, document.body));
    if (type === 'shake') {
      const menuOf = async (open: () => void) => {
        mark(fx);
        act(open);
        return screen.findByRole('menu');
      };
      const presetMenuOpen = () =>
        menuOf(() => {
          const b = document.querySelector('[data-tt-id="properties.effect.presets.user.1"]');
          if (b) fireEvent.contextMenu(b);
        });
      out.push(await settled('presetContextMenu', await presetMenuOpen()));
      fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
      const gridMenuOpen = () =>
        menuOf(() => {
          document.querySelector<HTMLElement>('[data-tt-id="properties.effect.presets.menu"]')?.click();
        });
      out.push(await settled('presetsContextMenu', await gridMenuOpen()));
      fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
      const dialogs = [
        [
          'Save as Preset',
          () => document.querySelector<HTMLElement>('[data-tt-id="properties.effect.presets.save"]')?.click(),
        ],
        [
          'Rename Preset',
          () => {
            screen.getByRole('menuitem', { name: 'Rename…' }).click();
          },
        ],
      ] as const;
      for (const [title, open] of dialogs) {
        if (title === 'Rename Preset') {
          await presetMenuOpen();
          await waitFor(() => {
            if (screen.getByRole('menuitem', { name: 'Rename…' }).getAttribute('aria-disabled') === 'true')
              throw new Error('Rename not enabled');
          });
        }
        mark(fx);
        act(() => {
          open();
        });
        const dialog = await screen.findByRole('dialog', { name: title });
        out.push(await settled(`dialog:${title}`, dialog));
        act(() => {
          dialog.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
        });
        await waitFor(() => {
          if (screen.queryByRole('dialog', { name: title })) throw new Error(`${title} still open`);
        });
      }
    }
    cleanup();
  }

  // M7 C7.3b (design note 7 §6): a particle effect's page for both effect types, a snow block among others and a magic
  // one with its variants, and the count that comes after it.
  for (const [type, elementType, particleType, variant] of [
    ['natureParticles', 'particleNature', 'snow', null],
    ['actionParticles', 'particleImpact', 'magic', 'bubbles'],
  ] as const) {
    const facts = effectTypes.find((t) => t.type === type);
    const own = facts?.particleTypes?.find((t) => t.type === particleType);
    if (!own) throw new Error(`no facts of ${particleType}`);
    const values = Object.fromEntries(
      Object.entries(own.paramsSchema.properties).map(([name, p]) => [name, p.default]),
    );
    const fx = host(true);
    fx.handlers['cell.selection.get'] = () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_fx', currentFrame: 1 });
    fx.handlers['element.get'] = () =>
      ok({ ...BONE_ELEMENT, id: 'el_fx', name: 'Fx', elementType, start: 1, duration: 48, loops: 1 });
    fx.handlers['playback.state.get'] = () => ok({ playing: false });
    fx.handlers['fx.types.get'] = () => ok(facts);
    fx.handlers['fx.spriteSet.list'] = () =>
      ok({
        spriteSets: own.spriteSets.map((id) => ({
          id,
          name: id,
          particleTypes: [particleType],
          variantCount: 1,
        })),
      });
    fx.handlers['effect_page'] = () => ({
      effectId: 'el_fx',
      asked: 1,
      frame: 1,
      inside: true,
      first: 1,
      last: 48,
      count: 2,
      previousBlock: null,
      nextBlock: 25,
      block: {
        id: 'pb_1',
        index: 0,
        type: particleType,
        variant,
        presetId: null,
        seed: 7,
        spriteSetId: null,
      },
      known: true,
      bounces: false,
      values: { ...values, firstFrame: 1, duration: 24, simulationStart: 1 },
      isKeyframe: false,
      animated: false,
      previousKey: null,
      nextKey: 30,
      drawings: 0,
      liveCount: null,
    });
    fx.handlers['fx.params.get'] = () => ok({ values: {}, isKeyframe: false, derived: { liveCount: 12 } });
    fx.handlers['fx.preset.list'] = () =>
      ok({
        presets: [
          {
            id: 'builtin.one',
            name: 'One',
            effectType: type,
            source: 'builtin',
            particleType,
            variant: null,
            tags: [],
          },
        ],
      });
    fx.handlers['fx.preset.get'] = () => ok({ thumbnail: 'iVBORw0KGgo=' });
    mount(fx, 'properties');
    await screen.findByText('Draw on Top Layer');
    mark(fx);
    act(() => {
      fireEvent.click(screen.getByRole('tab', { name: 'Element' }));
    });
    await screen.findByText('12 at this frame');
    await waitFor(() => {
      if (!document.querySelector('[data-tt-id="properties.effect.presets.builtin.one"] img'))
        throw new Error('no preset picture yet');
    });
    out.push(await settled(`float:properties:${type}`, document.body));
    cleanup();
  }

  // M7 C7.3b (design note 7 §8): the Effect preview panel, at rest with a kept frame, then while a job renders.
  for (const rendering of [false, true]) {
    const preview = host(true);
    preview.handlers['fx.preview.options.get'] = () =>
      ok({ size: 'quarter', followCurrentFrame: true, defaultRange: 'single' });
    preview.handlers['fx.preview.status.get'] = () =>
      ok({
        rendering,
        ...(rendering ? { jobId: 'job_1', step: 'frame 2 of 9', progress: 0.1 } : {}),
        cacheUsedMB: 0.5,
        usedPercent: 0.3,
        sizes: [{ size: 'quarter', width: 480, height: 270 }],
      });
    mark(preview);
    mount(preview, 'effectPreview');
    await screen.findByText('Quarter (480 x 270)');
    await screen.findByRole('button', { name: rendering ? 'Stop' : 'Render' });
    out.push(await settled(`float:effectPreview${rendering ? ':rendering' : ''}`, document.body));
    cleanup();
  }

  // M7 C7.1b (design note 3 §3): the Colour panel in a floating window, its context menu, and the dialogs of the
  // colour commands that collect a value first (§3.4).
  const colour = host(true);
  mark(colour);
  mount(colour, 'colour');
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="colour.swatch.col_wood"]')) throw new Error('no swatches yet');
  });
  out.push(await settled('float:colour', document.body));
  // A pointer resting on a swatch counts its uses (design note 3 §3.6).
  mark(colour);
  const skin = document.querySelector('[data-tt-id="colour.swatch.col_skin"]');
  if (skin) fireEvent.pointerEnter(skin);
  await waitFor(
    () => {
      if (document.querySelector('[data-tt-id="colour.usage"]')?.textContent !== 'Skin: 1 use in 1 drawing')
        throw new Error('no usage line yet');
    },
    { timeout: 3000 },
  );
  out.push(await settled('float:colour:usage', document.body));
  if (skin) fireEvent.pointerLeave(skin);
  const openColourMenu = async () => {
    act(() => {
      document.querySelector<HTMLElement>('[data-tt-id="colour.menuButton"]')?.click();
    });
    return screen.findByRole('menu');
  };
  mark(colour);
  out.push(await settled('colourContextMenu', await openColourMenu()));
  // Each item that opens a dialog: the dialog as it settles.
  const colourDialogs: [string, string][] = [
    ['newPalette', 'New Palette'],
    ['renamePalette', 'Rename Palette'],
    ['renameStyle', 'Rename Style'],
    ['exportPalette', 'Export Palette'],
    ['replaceUses', 'Replace Uses of a Colour'],
    ['missing', 'Missing Colours'],
  ];
  for (const [item, title] of colourDialogs) {
    if (!screen.queryByRole('menu')) await openColourMenu();
    mark(colour);
    act(() => {
      document.querySelector<HTMLElement>(`[data-tt-id="colour.contextMenu.${item}"]`)?.click();
    });
    const dialog = await screen.findByRole('dialog', { name: title });
    out.push(await settled(`dialog:${title}`, dialog));
    act(() => {
      dialog.querySelector<HTMLElement>('[data-tt-id$=".cancel"]')?.click();
    });
    await waitFor(() => {
      if (screen.queryByRole('dialog', { name: title })) throw new Error(`${title} still open`);
    });
  }
  cleanup();

  // M7 C7.1b (design note 3 §4): the colour editor's own window, on the current colour.
  const colourEditor = host(true);
  colourEditor.editorTarget = { paletteId: 'pal_1', colourId: 'col_skin', styleId: 'sty_day' };
  mark(colourEditor);
  mount(colourEditor, undefined, 'colourEditor');
  await waitFor(() => {
    if (document.querySelector<HTMLInputElement>('[data-tt-id="colourEditor.name"]')?.value !== 'Skin')
      throw new Error('the editor has not read its swatch');
  });
  out.push(await settled('colourEditor', document.body));
  cleanup();

  // The same window on a gradient: the gradient bar, its add row and its stops (design note 3 §4.3).
  const gradientEditor = host(true);
  gradientEditor.handlers['colour.swatch.get'] = () =>
    ok({
      paletteId: 'pal_1',
      index: 1,
      swatch: {
        colourId: 'col_sky',
        name: 'Sky',
        kind: 'linearGradient',
        deformable: false,
        values: {
          sty_day: {
            stops: [
              { position: 0, rgba: '#000000FF' },
              { position: 1, rgba: '#FFFFFFFF' },
            ],
          },
        },
      },
      resolved: {},
    });
  gradientEditor.editorTarget = { paletteId: 'pal_1', colourId: 'col_sky', styleId: 'sty_day' };
  mark(gradientEditor);
  mount(gradientEditor, undefined, 'colourEditor');
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="colourEditor.stop.1"]'))
      throw new Error('the bar has not drawn');
  });
  out.push(await settled('colourEditor:gradient', document.body));
  cleanup();

  // The same window on a texture: its properties (design note 3 §4.5).
  const textureEditor = host(true);
  textureEditor.handlers['colour.swatch.get'] = () =>
    ok({
      paletteId: 'pal_1',
      index: 2,
      swatch: {
        colourId: 'col_wood',
        name: 'Wood',
        kind: 'texture',
        deformable: false,
        values: { sty_day: { image: 'textures/wood.png', tile: true, width: 64, height: 32 } },
      },
      resolved: { image: 'textures/wood.png', tile: true, width: 64, height: 32 },
      width: 64,
      height: 32,
    });
  textureEditor.editorTarget = { paletteId: 'pal_1', colourId: 'col_wood', styleId: 'sty_day' };
  mark(textureEditor);
  mount(textureEditor, undefined, 'colourEditor');
  await waitFor(() => {
    if (document.querySelector<HTMLInputElement>('[data-tt-id="textureProperties.name"]')?.value !== 'Wood')
      throw new Error('the texture properties have not read their swatch');
  });
  out.push(await settled('colourEditor:texture', document.body));
  cleanup();
  return out;
}

/** The menu manifest's command items (the native menu, built by the host from `menu.json`). */
function menuActions(): Action[] {
  const out: Action[] = [];
  const walk = (items: unknown[], path: string) => {
    for (const raw of items) {
      const i = raw as {
        kind: string;
        command?: string;
        label?: string;
        params?: unknown;
        items?: unknown[];
        id?: string;
      };
      if (i.kind === 'command' && i.command) {
        const a: Action = {
          id: `menu:${path}/${i.label ?? i.command}`,
          surface: 'menu',
          commands: [i.command],
        };
        if (i.params !== undefined) a.params = i.params;
        out.push(a);
      }
      if (i.items) walk(i.items, `${path}/${i.label ?? i.id ?? ''}`);
    }
  };
  for (const m of menu.menus as { label: string; items: unknown[] }[]) walk(m.items, m.label);
  return out;
}

/** The keymap's default shortcuts (`keymap-default.json`), every platform. */
function keymapActions(): Action[] {
  return KEYMAP.bindings.map((b) => {
    const a: Action = {
      id: `key:${b.keys}@${b.context ?? 'global'}${b.platforms ? `[${b.platforms.join(',')}]` : ''}`,
      surface: 'keymap',
      commands: [b.commandId],
    };
    if (b.params !== undefined) a.params = b.params;
    return a;
  });
}

/** The default main toolbar (`toolbar-default.json`; a group item's command from `itemRef`). */
function toolbarActions(): Action[] {
  const out: Action[] = [];
  for (const item of TOOLBAR) {
    const ref = itemRef(item);
    if (ref)
      out.push({ id: `toolbar:${item}`, surface: 'toolbar', commands: [ref.commandId], params: ref.params });
  }
  return out;
}

function productFiles(): string[] {
  const out: string[] = [];
  const walk = (dir: string) => {
    for (const name of readdirSync(`${repo}${dir}`)) {
      const path = `${dir}/${name}`;
      if (statSync(`${repo}${path}`).isDirectory()) {
        walk(path);
        continue;
      }
      if (isProductFile(path)) out.push(path);
    }
  };
  for (const r of ['desktop/src', 'desktop/src-tauri/src']) walk(r);
  return out.sort();
}

/** Every command id quoted in product code, with its files: mentions, which bind nothing (D-35). */
function sourceUses(): { command: string; files: string[] }[] {
  const ids = new Map<string, Set<string>>();
  for (const path of productFiles()) {
    const text = readFileSync(`${repo}${path}`, 'utf8');
    for (const m of text.matchAll(/['"]([a-z][A-Za-z]*\.[A-Za-z][A-Za-z.]*[A-Za-z])['"]/g)) {
      const id = m[1] ?? '';
      if (!ids.has(id)) ids.set(id, new Set());
      ids.get(id)?.add(path);
    }
  }
  return [...ids.entries()]
    .map(([command, files]) => ({ command, files: [...files].sort() }))
    .sort((a, b) => a.command.localeCompare(b.command));
}

/** The calls of commands in product code (a test module of a Rust file, after `#[cfg(test)]`, is not product code):
 *  the gate checks the declared reads (`reads.json`) and the window gestures against them. */
function callSites(): { command: string; file: string }[] {
  const out: { command: string; file: string }[] = [];
  for (const path of productFiles()) {
    for (const command of callSitesOf(path, readFileSync(`${repo}${path}`, 'utf8')))
      out.push({ command, file: path });
  }
  return out.sort((a, b) => a.command.localeCompare(b.command) || a.file.localeCompare(b.file));
}

const byId = (a: { id: string; surface: string }, b: { id: string; surface: string }) =>
  a.surface.localeCompare(b.surface) || a.id.localeCompare(b.id);

describe('the parity manifest (parity note 9)', () => {
  it('PA1, PA4: every rendered action is declared, and the manifest is the generator output', async () => {
    const dom: Action[] = [];
    const guiOnly: { id: string; surface: string; reason: string }[] = [];
    const unbound: { surface: string; what: string }[] = [];
    const rendered = await surfaces();
    for (const s of rendered) {
      const c = collect(s.root, s.name);
      dom.push(...c.actions);
      guiOnly.push(...c.guiOnly);
      unbound.push(...c.unbound);
    }
    const dedupe = <T extends { id: string; surface: string }>(l: T[]) => {
      const seen = new Set<string>();
      return l.filter((x) => {
        const k = `${x.surface}\u0000${x.id}`;
        if (seen.has(k)) return false;
        seen.add(k);
        return true;
      });
    };
    const manifest = {
      $comment:
        'Generated by `pnpm --dir desktop parity:gen` (desktop/src/ui-bindings/parity.test.tsx); never edited by hand. Every GUI action of every surface with the commands it sends (parity note 9, rulings D-25, D-35); `callSites` are the product code calls the gate checks the declared reads and window gestures against; `uses` are mentions, which bind nothing.',
      version: 2,
      surfaces: rendered.map((s) => s.name),
      dom: dedupe(dom).sort(byId),
      guiOnly: dedupe(guiOnly).sort(byId),
      menu: menuActions(),
      keymap: keymapActions(),
      toolbar: toolbarActions(),
      gestures: GESTURES.rows,
      windowGestures: WINDOW_GESTURES.rows.map((r) => ({
        id: r.id,
        surface: r.surface,
        commands: r.commands,
      })),
      callSites: callSites(),
      // C43B-R3S-01 (ruling D-48): the queries each rendered surface sent while it opened and settled.
      surfaceReads: [
        ...new Map(
          rendered.flatMap((s) => s.reads.map((q) => [`${s.name}\u0000${q}`, { surface: s.name, query: q }])),
        ).values(),
      ].sort((a, b) => a.surface.localeCompare(b.surface) || a.query.localeCompare(b.query)),
      uses: sourceUses(),
    };
    const text = `${JSON.stringify(manifest, null, 2)}\n`;
    const path = `${here}parity.json`;
    if (process.env['TT_PARITY_WRITE'] === '1') writeFileSync(path, text);
    // PA1: no actionable element without a command or a listed GUI-only reason.
    expect(unbound).toEqual([]);
    expect(guiOnly.filter((g) => !(GUI_ONLY_REASONS as readonly string[]).includes(g.reason))).toEqual([]);
    // PA4: the committed manifest is exactly this.
    expect(readFileSync(path, 'utf8')).toBe(text);
  });

  it('D-35: each surface is collected (an undeclared element added to it fails PA1)', async () => {
    for (const s of await surfaces()) {
      const root = s.root.cloneNode(true) as Element;
      const stray = document.createElement('button');
      stray.setAttribute('data-tt-id', 'fixture.stray');
      root.appendChild(stray);
      const c = collect(root, s.name);
      expect(
        c.unbound.some((u) => u.what.startsWith('fixture.stray')),
        `${s.name}: an undeclared button is not reported`,
      ).toBe(true);
      const own = collect(s.root, s.name);
      expect(own.actions.length + own.guiOnly.length, `${s.name}: nothing collected`).toBeGreaterThan(0);
    }
  });

  it('D-35: a mention in the source is not a call site', () => {
    const text = "const label = 'keymap.export'; // see agent.server.set\nawait engine.run('job.list', {});";
    const found = tsCallSites(text, 'desktop/src/x.ts');
    expect(found).toEqual(['job.list']);
  });

  // C43B-R2S-01: call sites are executable call expressions, found with a parser. Each fixture holds one real call and
  // the same call where it does not execute; only the real one counts.
  it('C43B-R2S-01: a call in a comment, a string or a test helper is not a call site', () => {
    const comment = [
      "// engine.run('tool.settings.get', {})",
      "/* services.perform('edit.undo', {}) */",
      "/** useQuery(services, 'prefs.get', {}) */",
      "engine.run('job.list', {});",
    ].join('\n');
    expect(tsCallSites(comment, 'desktop/src/x.ts')).toEqual(['job.list']);
    const strings = [
      'const text = "engine.run(\'tool.settings.get\', {})";',
      "const tpl = `actions.perform('edit.undo', {})`;",
      "engine.run('job.list', {});",
    ].join('\n');
    expect(tsCallSites(strings, 'desktop/src/x.tsx')).toEqual(['job.list']);
    // A test helper and a test are not product code, whatever they call.
    const helper = "export const seed = () => engine.run('tool.settings.get', {});";
    expect(callSitesOf('desktop/src/test-support/helper.ts', helper)).toEqual([]);
    expect(callSitesOf('desktop/src/panels/x.test.tsx', helper)).toEqual([]);
    expect(callSitesOf('desktop/src/panels/x.ts', helper)).toEqual(['tool.settings.get']);
    // The store's slice table and `useQuery`'s second argument are read by the parser too.
    expect(
      tsCallSites(
        "export const SLICES = { a: ['app.state.get', {}] } as const;",
        'desktop/src/state/store.ts',
      ),
    ).toEqual(['app.state.get']);
    expect(tsCallSites("const r = useQuery(services, 'doc.validate', {});", 'desktop/src/x.tsx')).toEqual([
      'doc.validate',
    ]);
    // The host's Rust: comments, strings, raw strings and the test module do not count.
    const rust = [
      '// host.run("tool.settings.get", json!({}));',
      '/* q("prefs.get") /* nested */ still a comment */',
      'let s = "self.run(\\"edit.undo\\")";',
      'let r = r#"q("app.state.get")"#;',
      'host.run("job.list", json!({}));',
      'let a = Invocation::user("view.list", json!({}));',
      'Request { command: "window.panel.list" }',
      '#[cfg(test)]',
      'mod tests { fn t() { host.run("keymap.list", json!({})); } }',
    ].join('\n');
    expect(rustCallSites(rust)).toEqual(['job.list', 'view.list', 'window.panel.list']);
    expect(callSitesOf('desktop/src-tauri/src/x.rs', rust)).toEqual([
      'job.list',
      'view.list',
      'window.panel.list',
    ]);
    // Ruling D-48 item 7: a `#[cfg(test)]` on anything but the trailing test module fails closed (the file is refused,
    // not read only up to it): a test-only function followed by product code, and a test module with code after it.
    const early = [
      '#[cfg(test)]',
      'fn helper() {}',
      'fn product() { host.run("job.list", json!({})); }',
    ].join('\n');
    expect(() => rustCallSites(early)).toThrow(/trailing test module/);
    const notLast = [
      '#[cfg(test)]',
      'mod tests { fn t() {} }',
      'fn product() { host.run("job.list", json!({})); }',
    ].join('\n');
    expect(() => rustCallSites(notLast)).toThrow(/trailing test module/);
  });

  // C43B-R2S-01, C43B-R2-01: every surface key of `reads.json` is a surface the collector renders (or the native menu,
  // which the manifest collects from `menu.json`): an invented surface, or a real one renamed, is refused.
  it('C43B-R2-01: the surfaces reads.json names are collected surfaces', async () => {
    const reads = readJson('desktop/src/ui-bindings/reads.json') as { surfaces: Record<string, unknown> };
    const known = new Set([...(await surfaces()).map((x) => x.name), 'menu']);
    const unknown = (table: typeof reads) => Object.keys(table.surfaces).filter((name) => !known.has(name));
    expect(unknown(reads)).toEqual([]);
    const { 'dialog:Help': help, ...rest } = reads.surfaces;
    expect(unknown({ surfaces: { ...reads.surfaces, 'dialog:Nowhere': {} } })).toEqual(['dialog:Nowhere']);
    expect(unknown({ surfaces: { ...rest, helpWindow: help } })).toEqual(['helpWindow']);
  });
});
