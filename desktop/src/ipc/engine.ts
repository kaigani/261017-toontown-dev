// The engine API of the desktop shell (M4 C4.1; ADR-0021): one entry point for every command, request cancellation,
// the key dispatch, sensor reports, the resync snapshot, native file pickers, and the numbered engine event stream.
//
// Every value crosses as JSON text (ADR-0012). Command parameters are validated against the generated schemas
// before they are sent and every answer is validated as a command envelope, so UI code only ever sees checked data.
import type { HeldColour } from '../canvas/particleStore';
import { projectLeft } from '../state/readGate';
import { isAvailability, type Availability, type CommandRef } from '../shell/availability';
import { COMMAND_DEFS, COMMAND_INDEX } from './generated/commands';
import type { Defs, Schema } from './schema';
import { violations } from './schema';
import type { HostTransport, Unlisten } from './transport';
import type { ErrorInfo } from './types';
import { certifyWireText, decodeWireBytes, parseWireJson, stringifyWireJson } from './wireJson';

const DEFS: Defs = COMMAND_DEFS;

/** An executor error (11 §10). */
export interface CommandFailure extends ErrorInfo {
  readonly hint?: string;
}

/** The command result envelope (11 §7.2), the fields the shell reads. */
export interface Envelope {
  readonly status: 'ok' | 'error' | 'needs_confirmation';
  readonly result?: unknown;
  readonly error?: CommandFailure;
  readonly warnings: readonly { readonly code: string; readonly message: string }[];
  readonly documentRev?: number | bigint | null;
  readonly undo?: unknown;
  readonly changes?: readonly unknown[];
}

/** One engine event (11 §9.2), numbered by the host in delivery order. */
export interface EngineEvent {
  readonly seq: number;
  /** The engine generation that emitted it (0 at start, +1 per restart; ruling O-14). */
  readonly generation?: number;
  readonly name: string;
  readonly payload: unknown;
}

/** Window event fired when the window adopts a new engine generation (reports must be made again). */
export const GENERATION_EVENT = 'tt-engine-generation';

/** What a key press resolved to and, when it ran a command, its envelope. */
export interface KeyOutcome {
  readonly outcome: 'unbound' | 'suspended' | 'command';
  readonly keys: string;
  readonly reason?: string;
  readonly commandId?: string;
  readonly params?: Record<string, unknown>;
  readonly enabled?: boolean;
  readonly dialog?: boolean;
  readonly envelope?: Envelope;
}

/** A sensor report (ADR-0021): facts only the shell knows. */
export interface ShellReport {
  modal?: { kind: 'dialog' | 'gesture' | 'progress'; title: string } | null;
  textFocus?: boolean;
  /** The focused text field's kind (SI-193): the canvas's text editor gives undo and redo to the document. */
  textFieldKind?: 'canvasText' | 'ordinary';
  /** The view holding the keyboard focus: `timeline`, `xsheet`, or empty (Previous / Next Element follows it; M5
   *  ruling E-82 item 7). */
  focusedView?: 'timeline' | 'xsheet' | '';
  /** The panel a press landed in (the Timeline, the Exposure Sheet, the function editor or a view): the kernel makes it
   *  the focused panel (C81B-R1L-01). */
  pressedPanel?: string;
  description?: string;
  pointer?: string;
  /** The pointer's last position over a view's canvas, view pixels (View › Centre on Pointer, `view.pan.set
   *  {atPointer}`, 01 line 595; C61C-R1-01). */
  viewPointer?: { viewId: string; at: [number, number] | null };
  viewSizes?: Record<string, { width: number; height: number }>;
  /** The Timeline's track viewport width in pixels (`timeline.view.set`'s `lastFrame`; M5 C5.1). */
  timelineViewport?: number;
  /** The last frame the window presented during playback (frame-based playback waits for it, 09 line 170). */
  presentedFrame?: number;
  screens?: { x: number; y: number; width: number; height: number; scale: number }[];
  attached?: boolean;
  uiTree?: unknown;
  renderedSeq?: number;
  messageShown?: {
    messageId: string;
    severity: string;
    text: string;
    details?: unknown;
    suppressed?: boolean;
  };
}

/** A native file or folder picker request. */
export interface PickRequest {
  kind: 'open' | 'save' | 'folder';
  title: string;
  filters?: { name: string; extensions: string[] }[];
  defaultPath?: string;
}

/** Options of a command run. */
export interface RunOptions {
  /** The caller offers Cancel: the host links a cancellation flag to the request (ADR-0020 decision 8). */
  cancellable?: boolean;
  dryRun?: boolean;
  /** The colour editor window's own commits: the session they belong to, the number that came with its target (ruling
   *  G-34 item 1). Host data beside the call, not a parameter; no other window's is taken. */
  editorSession?: number | null;
  /** The release of an effect's slider: its press, the number `fxPreview` answered (ruling G-46 item 1). Host data beside
   *  the call too: the kernel refuses the release when the effect is no longer as the press found it. */
  effectPress?: number | null;
}

/** What a person's call carries beside its parameters. */
export type Beside = Pick<RunOptions, 'editorSession' | 'effectPress'>;

/** A command in flight. */
export interface Running {
  /** Request token when cancellable. */
  readonly token: string | null;
  readonly done: Promise<Envelope>;
}

/** One delivery of the agent token to this window (D-65 item 2). */
export interface TokenDelivery {
  token: string;
  delivery: number;
}

/** A canvas view that takes part in the window's commit trip (ruling F-75; design note 4 §8.5): the window's own commit,
 *  undo and redo bring its scene answer back with the command's answer. */
export interface SceneTripView {
  /** The stamps of the parts the view holds (its `known`, §13.1), or `undefined` (asked whole). */
  known(): Record<string, unknown> | undefined;
  /** The view's scene answer from the trip (as `canvasScene` would give it), or the host's error for it; `command` the
   *  command whose trip it was and `sentAt` when it was sent (`performance.now()`; the command-to-frame measurement). */
  deliver(entry: ({ answer: unknown } | { error: unknown }) & { command: string; sentAt: number }): void;
  /** The trip was sent at `sentAt` for `command`: the view's model as it was then is the one the frame must pass (the
   *  change notice may arrive before the trip's answer, so the model at delivery may already be the newer one). */
  sent?(command: string, sentAt: number): void;
}

/** The commands whose window answer may carry the views' scenes (F-75; the commit is `gestureCommit`). */
const SCENE_TRIP_COMMANDS = new Set(['edit.undo', 'edit.redo']);

export interface EngineApi {
  run(command: string, params?: Record<string, unknown>, options?: RunOptions): Running;
  /** F-75: registers a canvas view for the commit trip; the returned function unregisters it. */
  registerSceneView?(viewId: string, view: SceneTripView): () => void;
  /** M6 C6.2b (design note 10 §2): the function editor's plot (`function_plot`), on the generation the window follows;
   *  still unvalidated. Rejects with the host's error value. */
  functionPlot?(request: Record<string, unknown>): Promise<unknown>;
  /** The Motion tool's drag preview (`scene_path_preview`): the path through the dragged point. */
  scenePathPreview?(request: Record<string, unknown>): Promise<unknown>;
  /** A bone tool's drag preview (`scene_bone_preview`; ruling F-131 item 1): the bone overlay, the furniture, the skins'
   *  stamps and the skeletons' matrices as a release at the point would show them. */
  sceneBonePreview?(request: Record<string, unknown>): Promise<unknown>;
  /** The value a drag on an effect's control holds before its release (`fx_preview`; M7 design note 5 §2), or `null` to
   *  drop it: the Camera view's next scene answers show it, nothing is committed. Rejects with the command's refusal.
   *  Answers the number of a press (`press: true`; ruling G-46 item 1), else null. */
  fxPreview?(value: FxPreview | null): Promise<number | null>;
  /** The motion recording's dots for the samples so far (`record_dots`). */
  recordDots?(request: Record<string, unknown>): Promise<unknown>;
  /** The Edit Texture tool's press (`fill_press`; M7 design note 3 §6): `{view, x, y, modifiers}` answers
   *  `{grabId, handle, objectId}`; the release sends the gesture with the grab id. */
  fillPress?(request: Record<string, unknown>): Promise<unknown>;
  /** The Edit Texture tool's drag preview (`fill_preview`): `{grabId, x, y, samples}` answers `{commandId, matrix}`,
   *  the matrix a release at the point would commit (its command's dry run). */
  fillPreview?(request: Record<string, unknown>): Promise<unknown>;
  /** The motion point page's points (`motion_points`): the selected motion points with their node and values. */
  motionPoints?(request: Record<string, unknown>): Promise<unknown>;
  /** The page of a particle effect (`effect_page`; M7 design note 7 §6.1): `{effectId, frame}` answers the block at the
   *  frame, its values and what stands beside it, without stepping a simulation. */
  effectPage?(request: { effectId: string; frame: number }): Promise<unknown>;
  /** Asks for a page of the Properties panel in whichever window shows it (ruling G-47 item 10): a host relay, no state. */
  propertiesPage?(page: string): Promise<void>;
  /** The relay's messages, from this window or another's. */
  onPropertiesPage?(handler: (page: string) => void): Promise<Unlisten>;
  /** The colour editor's preview relay (`colour_preview`; M7 design note 3 §2, §4.2): the pending value of one colour
   *  in one style, or `null` to clear it, sent on to every window. It stores nothing in the kernel. */
  colourPreview?(preview: ColourPreview): Promise<void>;
  /** The relay's messages (`colour-preview`), from this window's editor or another's. */
  onColourPreview?(handler: (preview: ColourPreview) => void): Promise<Unlisten>;
  /** The colour editor's target as the kernel last told the host (`colour_editor_target`; design note 3 §4.1), or
   *  `null` when the editor is closed: the editor window reads it once it has subscribed. */
  colourEditorTarget?(): Promise<ColourEditorTarget | null>;
  /** The editor window committed or dropped its value after `{open: false}` and relayed `null`: the host closes it
   *  (`colour_editor_done`), unless the editor was opened again meanwhile. */
  colourEditorDone?(): Promise<void>;
  /** The kernel refused a commit the editor made while it closed or moved on: the main window says what of the swatch
   *  called `name` was not kept, and why (`colour_editor_refused`; ruling G-34 item 3). */
  colourEditorRefused?(refused: { name: string; part: RefusedPart; message: string }): Promise<void>;
  cancel(token: string): Promise<void>;
  /** The progress (0..1) of a cancellable request's preparation before the document thread (F-134; M8 C8.1b: a sound
   *  import's file read and decoded), `null` before and after it and for a request without one (`request_progress`). */
  requestProgress?(token: string): Promise<number | null>;
  dispatchKey(keys: string): Promise<KeyOutcome>;
  report(report: ShellReport): Promise<void>;
  /** The engine generation the window follows; sensor reports name it (ruling O-14). */
  readonly generation: () => number;
  /** Adopts a new engine generation (after a restart): later reports name it and the window re-reports its facts. */
  setGeneration(generation: number): void;
  /** The availability of command references (ruling O-10): the kernel's one answer for every GUI surface. */
  availability(refs: readonly CommandRef[]): Promise<Availability[]>;
  pickPath(request: PickRequest): Promise<string | null>;
  onEvent(handler: (event: EngineEvent) => void): Promise<Unlisten>;
  /** `canvas_scene` (M4 C4.2b; design note 1 §9): a Drawing view's composition, still unvalidated
   *  (`canvas/scene.ts` validates it). Rejects with the host's error value. */
  canvasScene(viewId: string, known?: Record<string, unknown>): Promise<unknown>;
  /** The last `canvas_scene` answer's arrival (epoch ms), decode time and size (M6 C6.1c step (b) measurements). */
  sceneDecode?(): { receivedAt: number; decodeMs: number; bytes: number } | null;
  /** `canvas_load`: one drawing's TTRD payload (validated by `canvas/format.ts`). Rejects with the host's error value. */
  canvasLoad(
    drawingId: string,
    bucket: number,
    outline?: boolean,
    fastPencil?: boolean,
    /** Which objects (M4 C4.3b, preview note §3): every object, the selected ones, or the rest. */
    part?: 'all' | 'selection' | 'rest',
    /** An outline entry's deformed outline (canvas-format §19.7): the skin element and the pose its `skinOutline` names.
     *  Rejects with `canvas.stale` when the pose is no longer the element's. */
    skin?: { elementId: string; pose: string; viewId?: string },
  ): Promise<ArrayBuffer>;
  /** `canvas_image` (canvas-format §23): a texture image's premultiplied pixels, at most `maxSide` a side (validated by
   *  `canvas/fillPaint.ts`). Rejects with the host's error value (`ref.notFound`). */
  canvasImage?(image: string, maxSide: number): Promise<ArrayBuffer>;
  /** `canvas_skin` (canvas-format §19.4): a skin element's TTSK payload when its stamp is still `stamp` (validated by
   *  `canvas/skin.ts`). Rejects with the host's error value (`canvas.stale`, `canvas.pending`, `ref.notFound`). */
  canvasSkin?(elementId: string, stamp: string, viewId?: string): Promise<ArrayBuffer>;
  /** `canvas_picture` (canvas-format §24.6): the final renderer's picture of a Camera view, TTPX (decoded by
   *  `canvas/effectFallback.ts`), for a canvas of `width` × `height` device pixels at `scale` of them a view unit. Rejects
   *  with the host's error value (`canvas.stale` when the view asked again, `limit.exceeded`). */
  canvasPicture?(request: {
    viewId: string;
    width: number;
    height: number;
    scale: number;
  }): Promise<ArrayBuffer>;
  /** `preview_picture` (canvas-format §25.9): the effect preview's kept picture of a frame of the current scene, TTPX
   *  (decoded by `panels/effectPreviewModel.ts`), without pixels when none is kept. Rejects with the host's error value
   *  (`fx.previewSizeUnavailable`). */
  previewPicture?(request: { frame: number; size: string }): Promise<ArrayBuffer>;
  /** `canvas_particles` (canvas-format §25.2): the places of the particles a Camera view's scene answer shows, by the
   *  draws' stamps, TTPP (decoded by `canvas/particles.ts`). `opening` and `generation` are the scene answer's. Rejects with
   *  the host's error value (`canvas.stale` when the view shows others or has asked again, `limit.exceeded`). */
  canvasParticles?(request: {
    viewId: string;
    stamps: readonly string[];
    opening: bigint;
    generation: bigint;
  }): Promise<ArrayBuffer>;
  /** `canvas_sprites` (canvas-format §25.6): the pictures of an artwork's sprites, TTSP (decoded by
   *  `canvas/particles.ts`). `step`: the square root of two to this power is the texels a drawing unit, lowered until the
   *  pixels take at most `mostBytes`. Rejects with the host's error value (`canvas.stale` when the view shows others or
   *  has asked again for this artwork, `limit.exceeded`). `held`: the colours being chosen in the colour editor, which a
   *  custom sprite is drawn in. */
  canvasSprites?(request: {
    viewId: string;
    sprites: string;
    step: number;
    mostBytes: number;
    held?: readonly HeldColour[];
    opening: bigint;
    generation: bigint;
  }): Promise<ArrayBuffer>;
  /** `gesture_commit` (M4 C4.2b; design note 2 §6): a gesture made in a view window, as `pointer` request fields; the
   *  host runs the headless `pointer` driver with the user's origin and answers its envelope. The request names the
   *  generation the window follows; a gesture of a replaced engine is refused, nothing run (D-7b). */
  gestureCommit(request: {
    view: string;
    pointerType?: 'mouse' | 'pen' | 'penEraser';
    events: unknown[];
    agentRequest?: number;
    /** The grab a scene view's press recorded (`sceneGesture`; design note 2 §7): the gesture acts on what it found. */
    grabId?: number;
  }): Promise<Envelope>;
  /** `gesture_abort` (P2; SI-135): a user press interrupted the agent gesture `agentRequest` the window was playing. */
  gestureAbort(agentRequest: number): Promise<void>;
  /** An agent's Shift+F10 the host routes to this window (`agent-context-menu`; M5 rulings E-48, E-52). */
  onAgentContextMenu(handler: (request: AgentContextMenu) => void): Promise<Unlisten>;
  /** `context_menu_answer` (M5 ruling E-52): what the window did with a routed Shift+F10, which answers the agent's
   *  `key` call: `opened` (a menu opened), `noMenu` (the control offers none), `notFound` (no such control). */
  /** `thumbnails_read` (M5 ruling E-56): the drawings' thumbnails the cache holds now, the rest queued off the document
   *  thread and announced by `shell.thumbnailsReady`; each read replaces the queue (ask for what is shown). */
  thumbnailsRead(items: readonly { drawingId: string; size: number }[]): Promise<ThumbnailRead>;
  /** `xsheet_view_read` (M5 C5.2b): the Exposure Sheet's view state (display options, panels, column widths), as
   *  `shell.xsheetView` carries it on a change; the panel reads it when it mounts. */
  xsheetViewRead(): Promise<unknown>;
  contextMenuAnswer(answer: {
    agentRequest: number;
    outcome: 'opened' | 'noMenu' | 'notFound' | 'notRendered';
    target: string | null;
    menuId: string | null;
  }): Promise<void>;
  /** `text_input` (M4 C4.4b, design note 5 §4): one input of the Text tool's editor into the kernel's input path (typed
   *  text, an editing key, a paste or a cut), on the generation the window follows (D-7b). */
  textInput(input: {
    kind: 'text' | 'key' | 'paste' | 'cut';
    text?: string;
    keys?: string;
  }): Promise<Envelope>;
  /** `timing_gesture` (M5 C5.1b; reviews/M5-design-timeline-view.md section 3): a press, release or abort in the
   *  Timeline, through the kernel's timing-gesture interpreter on the generation the window follows (D-7b). The press
   *  answers `{grabId, target}`; the release `{plan, envelopes}` or `{cancelled: true, error}` (E-10, E-23, E-28); the
   *  abort `{aborted: true}`. A refusal (no project, a stale generation, an unknown grab) is `{ok: false, error}`. */
  timingGesture(request: TimingGestureRequest): Promise<TimingGestureAnswer>;
  /** `scene_gesture` (M6 C6.1b; design note 2 §7): a press in a scene view records what it grabs and answers
   *  `{grabId, tool, grab}` (the release is `gestureCommit` with the grab id); an abort drops the grab (Escape, a lost
   *  capture). On the generation the window follows (D-7b); a refusal is `{ok: false, error}`. */
  sceneGesture(request: SceneGestureRequest): Promise<TimingGestureAnswer>;
  /** `canvas_presence`: this window's canvas for `viewId` is at `rect` (view pixels), or (`null`) went away. */
  canvasPresence(
    viewId: string,
    rect: { x: number; y: number; w: number; h: number } | null,
    dpr: number,
  ): Promise<void>;
  /** Agent gestures the host routes to this window (`agent-input`; design note 2 §6). */
  onAgentInput(handler: (input: AgentInput) => void): Promise<Unlisten>;
  /** `agent_token` (D-62 item 2, D-65 item 2): a numbered delivery of the agent token, for Preferences › Agent access
   *  to show to the person or copy; never a registry command, so no agent reaches it. The host counts the delivery as
   *  possibly on screen until `tokenHidden(delivery)`. `null` when nothing was delivered (a window capture runs). */
  agentToken(): Promise<TokenDelivery | null>;
  /** `agent_acting` (D-86 item 2): the agents' requests running now, `seq` the number of the last `shell.agentActing`
   *  notice they reflect, for a window that mounts while an agent acts. */
  agentActing(): Promise<{ generation: number; seq: number; acting: unknown[] }>;
  /** `token_hidden` (D-65 item 2): this window acknowledges `delivery` hidden: the mask painted over it, or the token
   *  never painted (a Copy, or an answer that came after its reveal ended). */
  tokenHidden(delivery: number): Promise<void>;
  /** `token-hide`: a window capture is about to run; a shown token must be masked now. */
  onTokenHide(handler: () => void): Promise<Unlisten>;
  /** `page_ready` (D-69 item 1, D-72 item 1): this window's document has painted after its bootstrap. Whether the host
   *  accepted it: only for a navigation it saw start and finish, once; it then retires the token deliveries of the
   *  document this one replaced and lets captures of the window through again. */
  pageReady(): Promise<boolean>;
  /** `token_field` (D-69 item 1): the main window shows the token field (`true`, from its mount) or no longer does. */
  tokenField(present: boolean): Promise<void>;
  /** `token_rect` (D-69 item 1): the answer to a `token-rect` request: the field's rectangle in CSS pixels, or `null`. */
  tokenRect(request: number, rect: TokenRect | null): Promise<void>;
  /** `token-rect`: the host asks where the token field is, just before and just after a capture of the main window. */
  onTokenRect(handler: (request: number) => void): Promise<Unlisten>;
}

/** One pointer sample of a Timeline gesture, in the surface's own pixels, with the modifiers held (kernel names). */
export interface TimingSample {
  readonly x: number;
  readonly y: number;
  readonly modifiers: readonly string[];
  /** The Exposure Sheet's scroll when the sample was taken, when the window scrolled it during the drag (its edge
   *  auto-scroll, 04 line 818; ruling E-82 item 3); absent, the press layout's. */
  readonly scrollTop?: number;
  readonly scrollLeft?: number;
}

/** A timing gesture's layout, captured at the press (the kernel's `GestureLayout`): the Timeline's surfaces, or the
 *  Exposure Sheet's grid and headers (M5 C5.2b), which scroll their columns by `scrollLeft` and may show the static
 *  light-table panel as a drop target (`lightTable`, in the surface's own pixels). */
export interface TimingLayout {
  readonly surface: 'layers' | 'tracks' | 'ruler' | 'xsheetGrid' | 'xsheetHeaders';
  readonly zoomLevel: number;
  readonly firstFrame: number;
  readonly scrollTop: number;
  readonly scrollLeft?: number;
  readonly lightTable?: {
    readonly x: number;
    readonly y: number;
    readonly width: number;
    readonly height: number;
  };
  readonly platform: 'windows' | 'macos' | 'linux';
}

export type TimingGestureRequest =
  | { readonly phase: 'press'; readonly layout: TimingLayout; readonly sample: TimingSample }
  | { readonly phase: 'release'; readonly grabId: number; readonly samples: readonly TimingSample[] }
  | { readonly phase: 'abort'; readonly grabId: number };

/** A scene view's press (view pixels, the modifiers held) or the abort of its grab (M6 C6.1b). */
export type SceneGestureRequest =
  | {
      readonly phase: 'press';
      readonly view: string;
      readonly x: number;
      readonly y: number;
      readonly modifiers: readonly string[];
    }
  | {
      readonly phase: 'abort';
      readonly grabId: number;
      /** A lost capture asks the comparison a release makes (ruling F-45 item 1): the answer refuses
       *  `gesture.targetChanged` when a target changed; Escape leaves it out and only drops the grab. */
      readonly check?: boolean;
    };

export type TimingGestureAnswer =
  | { readonly ok: true; readonly value: Readonly<Record<string, unknown>> }
  | { readonly ok: false; readonly error: CommandFailure };

/** The token field's rectangle in the window's CSS pixels (D-69 item 1). */
export interface TokenRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** An agent's `pointer` request routed to this window (attached mode). */
/** One thumbnail's identity: the drawing at a revision, at a size (E-56). */
export interface ThumbnailKey {
  drawingId: string;
  rev: number;
  size: number;
}

/** `thumbnails_read`'s answer: ready now (PNG, base64), queued, and drawings the document does not have. */
export interface ThumbnailRead {
  ready: (ThumbnailKey & { png: string })[];
  pending: ThumbnailKey[];
  missing: string[];
  /** Renders that failed at that revision (not queued again until the drawing changes; M5 ruling E-70). */
  failed: ThumbnailKey[];
  /** The read's snapshot was of a project since replaced: nothing answered or queued; read again (ruling E-74). */
  stale?: boolean;
}

/** An agent's Shift+F10 routed to this window: the control its `view` named (by window id), or `null` for the focused
 *  one. */
export interface AgentContextMenu {
  requestId: number;
  target: string | null;
  generation: number;
  /** The caller's budget at the host, in milliseconds (M5 ruling E-63): past it the caller has its timeout. */
  budgetMs: number | null;
}

/** One colour preview relay message (M7 design note 3 §4.2): `value` is the swatch value as `colour.swatch.get`
 *  answers it (decoded by `canvas/colourPreview.ts`), or `null` to clear the colour's preview. */
export interface ColourPreview {
  colourId: string;
  styleId: string;
  value: Record<string, unknown> | null;
}

/** A held value of an effect: parameters as `fx.params.set` takes them, a shadow's transform, or a particle block's
 *  settings as `fx.block.set` takes them. `frame` is the current one at the press. */
export type FxPreview = { effectId: string; frame: number } & (
  | { values: Record<string, unknown> }
  | { transform: Record<string, unknown> }
  | { settings: { blockId: string; values: Record<string, unknown> } }
  | { press: true }
);

/** The swatch the colour editor edits, in the style it edits (`shell.colourEditor`, `colour_editor_target`). */
export interface ColourEditorTarget {
  paletteId: string;
  colourId: string;
  styleId: string;
  /** The editor's session for this target, the kernel's number: sent back beside each commit made in it. */
  session: number | null;
}

/** What was not kept: the edit (a value, or a texture's form), the name alone, or the swatch as a Cancel puts it back. */
export type RefusedPart = 'edit' | 'name' | 'cancel';

/** A target from the host's answer or a notice's payload, or `null`. */
export function colourEditorTargetOf(v: unknown): ColourEditorTarget | null {
  if (typeof v !== 'object' || v === null) return null;
  const o = v as Record<string, unknown>;
  const [p, c, s, n] = [o['paletteId'], o['colourId'], o['styleId'], o['session']];
  return typeof p === 'string' && typeof c === 'string' && typeof s === 'string'
    ? { paletteId: p, colourId: c, styleId: s, session: typeof n === 'number' ? n : null }
    : null;
}

export interface AgentInput {
  requestId: number;
  viewId: string;
  /** The engine generation it was routed on: played only while the window follows it (D-7b). */
  generation: number;
  request: Record<string, unknown>;
}

export const ENGINE_EVENT = 'engine-event';

interface IndexEntry {
  readonly params: string;
  readonly result: string;
}

const INDEX = COMMAND_INDEX as unknown as Readonly<Record<string, IndexEntry>>;

function ref(name: string): Schema {
  return { $ref: `#/$defs/${name}` };
}

/** A local refusal shaped like an executor error, so callers handle one kind of failure. */
export function localFailure(code: string, message: string, details?: unknown): Envelope {
  return { status: 'error', error: { code, message, details }, warnings: [] };
}

/** Whether a failure is the caller's own cancellation (SI-111: `command.timeout` with `reason: "cancelled"`). */
export function isCancelled(env: Envelope): boolean {
  if (env.error?.code !== 'command.timeout') return false;
  const d = env.error.details;
  return typeof d === 'object' && d !== null && (d as Record<string, unknown>)['reason'] === 'cancelled';
}

/** Whether a failure is a request the engine restart cut off (ruling O-14: `reason: "engineRestarted"`). */
export function isRestarted(env: Envelope): boolean {
  if (env.error?.code !== 'command.timeout') return false;
  const d = env.error.details;
  return (
    typeof d === 'object' && d !== null && (d as Record<string, unknown>)['reason'] === 'engineRestarted'
  );
}

/** Checks parameters against a command's generated schema; returns the problems (empty when valid). */
export function paramProblems(command: string, params: unknown): string[] {
  const entry = Object.prototype.hasOwnProperty.call(INDEX, command) ? INDEX[command] : undefined;
  if (!entry) return [`unknown command ${command}`];
  return violations(ref(entry.params), params, '', DEFS);
}

/** The last `canvas_scene` answer's arrival (epoch ms), decode time and size (M6 C6.1c step (b) measurements). */
let lastSceneDecode: { receivedAt: number; decodeMs: number; bytes: number } | null = null;

function decode(value: unknown): unknown {
  if (typeof value === 'string') return parseWireJson(value);
  if (value instanceof ArrayBuffer) {
    const text = decodeWireBytes(value);
    return text === undefined ? undefined : parseWireJson(text);
  }
  return value;
}

function asEnvelope(value: unknown): Envelope | undefined {
  try {
    let text: string | undefined;
    if (typeof value === 'string') text = value;
    else if (value instanceof ArrayBuffer) text = decodeWireBytes(value);
    if (text !== undefined) return certifyWireText<Envelope>(text, ref('envelope.root'), DEFS);
    return violations(ref('envelope.root'), value, '', DEFS).length === 0 ? (value as Envelope) : undefined;
  } catch {
    return undefined;
  }
}

/** The kernel's refusal in a host command's rejection: its code and its line. */
export function refusalOf(error: unknown): { code: string; message: string } {
  const e = failureOf(error).error;
  return { code: e?.code ?? 'ipc.failed', message: e?.message ?? String(error) };
}

function failureOf(error: unknown): Envelope {
  try {
    const v = decode(error);
    if (typeof v === 'object' && v !== null && typeof (v as Record<string, unknown>)['code'] === 'string') {
      const e = v as CommandFailure;
      return { status: 'error', error: e, warnings: [] };
    }
  } catch {
    // fall through
  }
  return localFailure('ipc.failed', error instanceof Error ? error.message : String(error));
}

let nextToken = 1;

/**
 * The JSON text of a `gesture_commit` request (C42B-R1-04): the native writer when every value is what the wire writer
 * would write the same way (finite numbers below 2^53, ASCII strings, no `bigint`): the collector's events always
 * are, and a 10,000-sample gesture then costs about 1 ms instead of 18; anything else goes through the wire writer.
 */
export function gestureJson(request: Record<string, unknown>): string {
  const plain = (v: unknown, depth: number): boolean => {
    if (depth > 8) return false;
    if (v === null || typeof v === 'boolean') return true;
    if (typeof v === 'number') return Number.isFinite(v) && Math.abs(v) < 2 ** 53;
    if (typeof v === 'string') return /^[\x20-\x7e]*$/.test(v);
    if (Array.isArray(v)) return v.every((x) => plain(x, depth + 1));
    if (typeof v === 'object' && Object.getPrototypeOf(v) === Object.prototype) {
      return Object.values(v).every((x) => x === undefined || plain(x, depth + 1));
    }
    return false;
  };
  return plain(request, 1) ? JSON.stringify(request) : stringifyWireJson(request);
}

/** This page's id for the order of its sensor reports (E-63), and their count. */
const REPORT_PAGE = `${String(Date.now())}-${Math.random().toString(36).slice(2)}`;
let reportSeq = 0;

export function createEngineApi(transport: HostTransport): EngineApi {
  const invoke = async (command: string, args: unknown): Promise<unknown> =>
    transport.invoke(command, { json: stringifyWireJson(args) });
  let generation = 0;
  /** The last notice of a project opened or closed that was heard: its generation and number. */
  let leftAt = '';
  // F-75 (design note 4 §8.5): the open canvas views, asked in the window's commit trip.
  const sceneViews = new Map<string, SceneTripView>();
  const sceneAsks = (command: string, sentAt: number): Record<string, unknown>[] =>
    [...sceneViews].map(([viewId, v]) => {
      v.sent?.(command, sentAt);
      const known = v.known();
      return known ? { viewId, known } : { viewId };
    });
  /** The command's answer from a trip that asked for scenes: each view's entry handed to it, the envelope returned. The
   *  host answers `{envelope, scenes}` only for a step; otherwise the envelope as before. */
  const unwrapScenes = (value: unknown, command: string, sentAt: number): unknown => {
    const v = decode(value);
    if (typeof v !== 'object' || v === null || !('envelope' in v)) return value;
    const o = v as { envelope: unknown; scenes?: unknown };
    for (const e of Array.isArray(o.scenes) ? (o.scenes as unknown[]) : []) {
      if (typeof e !== 'object' || e === null) continue;
      const entry = e as Record<string, unknown>;
      const view = typeof entry['viewId'] === 'string' ? sceneViews.get(entry['viewId']) : undefined;
      if (!view) continue;
      view.deliver(
        'answer' in entry
          ? { answer: entry['answer'], command, sentAt }
          : { error: entry['error'], command, sentAt },
      );
    }
    return o.envelope;
  };

  return {
    generation: () => generation,
    async functionPlot(request) {
      return decode(await invoke('function_plot', { ...request, generation }));
    },
    async scenePathPreview(request) {
      return decode(await invoke('scene_path_preview', { ...request, generation }));
    },
    async sceneBonePreview(request) {
      return decode(await invoke('scene_bone_preview', { ...request, generation }));
    },
    async fxPreview(value) {
      const answer = decode(await invoke('fx_preview', { value, generation })) as { press?: unknown } | null;
      return typeof answer?.press === 'number' ? answer.press : null;
    },
    async recordDots(request) {
      return decode(await invoke('record_dots', { ...request, generation }));
    },
    async fillPress(request) {
      return decode(await invoke('fill_press', { ...request, generation }));
    },
    async fillPreview(request) {
      return decode(await invoke('fill_preview', { ...request, generation }));
    },
    async motionPoints(request) {
      return decode(await invoke('motion_points', { ...request, generation }));
    },
    async effectPage(request) {
      return decode(await invoke('effect_page', { ...request, generation }));
    },
    async propertiesPage(page) {
      await invoke('properties_page', { page });
    },
    onPropertiesPage(handler) {
      return transport.listen('properties-page', (payload) => {
        const v: unknown = decode(payload);
        const page = typeof v === 'object' && v !== null ? (v as Record<string, unknown>)['page'] : null;
        if (typeof page === 'string') handler(page);
      });
    },
    async colourPreview(preview) {
      await invoke('colour_preview', { ...preview });
    },
    onColourPreview(handler) {
      return transport.listen('colour-preview', (payload) => {
        try {
          const v = decode(payload);
          if (typeof v !== 'object' || v === null) return;
          const o = v as Record<string, unknown>;
          const value = o['value'];
          if (typeof o['colourId'] !== 'string' || typeof o['styleId'] !== 'string') return;
          if (value !== null && (typeof value !== 'object' || Array.isArray(value))) return;
          handler({
            colourId: o['colourId'],
            styleId: o['styleId'],
            value: value as Record<string, unknown> | null,
          });
        } catch {
          // A malformed message can only come from a version mismatch; it is dropped (the committed value is drawn).
        }
      });
    },
    async colourEditorTarget() {
      return colourEditorTargetOf(decode(await invoke('colour_editor_target', {})));
    },
    async colourEditorDone() {
      await invoke('colour_editor_done', {});
    },
    async colourEditorRefused(refused) {
      await invoke('colour_editor_refused', { ...refused });
    },
    registerSceneView(viewId, view) {
      sceneViews.set(viewId, view);
      return () => {
        if (sceneViews.get(viewId) === view) sceneViews.delete(viewId);
      };
    },
    setGeneration(next) {
      if (next === generation) return;
      generation = next;
      if (typeof window !== 'undefined')
        window.dispatchEvent(new CustomEvent(GENERATION_EVENT, { detail: next }));
    },
    run(command, params = {}, options = {}) {
      const problems = paramProblems(command, params);
      if (problems.length > 0) {
        return {
          token: null,
          done: Promise.resolve(
            localFailure('arg.invalid', `invalid parameters for ${command}: ${problems.join('; ')}`, {
              problems,
            }),
          ),
        };
      }
      const token = options.cancellable ? `r${String(nextToken++)}` : null;
      const request: Record<string, unknown> = { command, params };
      if (token) request['requestToken'] = token;
      if (options.dryRun) request['options'] = { dryRun: true };
      if (typeof options.editorSession === 'number') request['editorSession'] = options.editorSession;
      if (typeof options.effectPress === 'number') request['effectPress'] = options.effectPress;
      // F-75: the window's undo and redo bring the open views' scenes back in the same trip.
      const trip = SCENE_TRIP_COMMANDS.has(command) && !options.dryRun && sceneViews.size > 0;
      const sentAt = typeof performance === 'undefined' ? 0 : performance.now();
      if (trip) request['scenes'] = sceneAsks(command, sentAt);
      const done = invoke('run_command', request).then(
        (value) =>
          asEnvelope(trip ? unwrapScenes(value, command, sentAt) : value) ??
          localFailure('ipc.invalidResponse', `the answer to ${command} is not a command envelope`),
        (error: unknown) => failureOf(error),
      );
      return { token, done };
    },
    async cancel(token) {
      await invoke('cancel_request', { token });
    },
    async requestProgress(token) {
      const v = decode(await invoke('request_progress', { token }));
      const f = typeof v === 'object' && v !== null ? (v as Record<string, unknown>)['fraction'] : null;
      return typeof f === 'number' && Number.isFinite(f) ? Math.max(0, Math.min(1, f)) : null;
    },
    async dispatchKey(keys) {
      const v = decode(await invoke('dispatch_key', { keys }));
      return v as KeyOutcome;
    },
    async report(report) {
      // Numbered in this page's order (M5 ruling E-63): the host keeps the newest of a window's facts even when its
      // reports arrive out of order; a reload is a new page with its own numbering.
      reportSeq += 1;
      await invoke('report_shell', {
        ...report,
        generation,
        reportOrder: { page: REPORT_PAGE, seq: reportSeq },
      });
    },
    async availability(refs) {
      const v = decode(await invoke('availability', { refs }));
      return Array.isArray(v) ? v.filter(isAvailability) : [];
    },
    async pickPath(request) {
      const v = decode(await invoke('pick_path', request));
      if (typeof v === 'object' && v !== null) {
        const path = (v as Record<string, unknown>)['path'];
        return typeof path === 'string' ? path : null;
      }
      return null;
    },
    async canvasScene(viewId, known) {
      // Form 1.4 (docs/canvas-format.md §13): the stamps of the parts the canvas holds, so only what changed is sent.
      const raw = await invoke('canvas_scene', known ? { viewId, known } : { viewId });
      // M6 C6.1c step (b): the decode's time and the answer's size, read by the canvas's measurements.
      const receivedAt = performance.timeOrigin + performance.now();
      const t0 = performance.now();
      const v = decode(raw);
      lastSceneDecode = {
        receivedAt,
        decodeMs: performance.now() - t0,
        bytes: raw instanceof ArrayBuffer ? raw.byteLength : typeof raw === 'string' ? raw.length : 0,
      };
      return v;
    },
    sceneDecode() {
      return lastSceneDecode;
    },
    async agentActing() {
      const v = decode(await invoke('agent_acting', {}));
      const o = typeof v === 'object' && v !== null ? (v as Record<string, unknown>) : {};
      return {
        generation: typeof o['generation'] === 'number' ? o['generation'] : 0,
        seq: typeof o['seq'] === 'number' ? o['seq'] : 0,
        acting: Array.isArray(o['acting']) ? (o['acting'] as unknown[]) : [],
      };
    },
    async agentToken() {
      const v = decode(await invoke('agent_token', {}));
      const o = typeof v === 'object' && v !== null ? (v as Record<string, unknown>) : {};
      const token = o['token'];
      const delivery = o['delivery'];
      return typeof token === 'string' && typeof delivery === 'number' ? { token, delivery } : null;
    },
    async tokenHidden(delivery) {
      decode(await invoke('token_hidden', { delivery }));
    },
    onTokenHide(handler) {
      return transport.listen('token-hide', () => {
        handler();
      });
    },
    async pageReady() {
      const v = decode(await invoke('page_ready', {}));
      return typeof v === 'object' && v !== null && (v as Record<string, unknown>)['accepted'] === true;
    },
    async tokenField(present) {
      decode(await invoke('token_field', { present }));
    },
    async tokenRect(request, rect) {
      decode(await invoke('token_rect', { request, rect }));
    },
    onTokenRect(handler) {
      return transport.listen('token-rect', (payload) => {
        const request =
          typeof payload === 'object' && payload !== null
            ? (payload as Record<string, unknown>)['request']
            : null;
        if (typeof request === 'number') handler(request);
      });
    },
    async gestureCommit(request) {
      try {
        // F-75: the user's own commit brings the open views' scenes back in the same trip (an agent's gesture the
        // window played goes by the notice, as any other source of change).
        const trip = request.agentRequest === undefined && sceneViews.size > 0;
        const sentAt = typeof performance === 'undefined' ? 0 : performance.now();
        const v = await transport.invoke('gesture_commit', {
          json: gestureJson(
            trip
              ? { ...request, generation, scenes: sceneAsks('gesture_commit', sentAt) }
              : { ...request, generation },
          ),
        });
        return (
          asEnvelope(trip ? unwrapScenes(v, 'gesture_commit', sentAt) : v) ??
          localFailure('ipc.invalidResponse', 'the answer to a gesture is not a command envelope')
        );
      } catch (error) {
        return failureOf(error);
      }
    },
    async gestureAbort(agentRequest) {
      await invoke('gesture_abort', { agentRequest });
    },
    onAgentContextMenu(handler) {
      return transport.listen('agent-context-menu', (payload) => {
        try {
          const v = decode(payload);
          if (typeof v !== 'object' || v === null) return;
          const o = v as Record<string, unknown>;
          const target = o['target'];
          if (typeof o['requestId'] !== 'number' || typeof o['generation'] !== 'number') return;
          if (target !== null && typeof target !== 'string') return;
          const budget = o['budgetMs'];
          handler({
            requestId: o['requestId'],
            target,
            generation: o['generation'],
            budgetMs: typeof budget === 'number' ? budget : null,
          });
        } catch {
          // A malformed message can only come from a version mismatch; it is dropped (the agent's call times out).
        }
      });
    },
    async thumbnailsRead(items) {
      const v = decode(await invoke('thumbnails_read', { items }));
      const o = (typeof v === 'object' && v !== null ? v : {}) as Record<string, unknown>;
      const list = <T>(x: unknown): T[] => (Array.isArray(x) ? (x as T[]) : []);
      return {
        ready: list<ThumbnailKey & { png: string }>(o['ready']),
        pending: list<ThumbnailKey>(o['pending']),
        missing: list<string>(o['missing']),
        failed: list<ThumbnailKey>(o['failed']),
        ...(o['stale'] === true ? { stale: true } : {}),
      };
    },
    async xsheetViewRead() {
      return decode(await invoke('xsheet_view_read', {}));
    },
    async contextMenuAnswer(answer) {
      await invoke('context_menu_answer', answer);
    },
    async textInput(input) {
      try {
        const v = await transport.invoke('text_input', { json: JSON.stringify({ ...input, generation }) });
        return (
          asEnvelope(v) ??
          localFailure('ipc.invalidResponse', 'the answer to a text input is not a command envelope')
        );
      } catch (error) {
        return failureOf(error);
      }
    },
    async timingGesture(request) {
      try {
        const v = decode(
          await transport.invoke('timing_gesture', { json: gestureJson({ ...request, generation }) }),
        );
        if (typeof v === 'object' && v !== null && !Array.isArray(v)) {
          return { ok: true, value: v as Record<string, unknown> };
        }
        return {
          ok: false,
          error: {
            code: 'ipc.invalidResponse',
            message: 'the answer to a Timeline gesture is not an object',
          },
        };
      } catch (error) {
        const failure = failureOf(error).error;
        return { ok: false, error: failure ?? { code: 'ipc.failed', message: String(error) } };
      }
    },
    async sceneGesture(request) {
      try {
        const v = decode(
          await transport.invoke('scene_gesture', { json: gestureJson({ ...request, generation }) }),
        );
        if (typeof v === 'object' && v !== null && !Array.isArray(v)) {
          return { ok: true, value: v as Record<string, unknown> };
        }
        return {
          ok: false,
          error: { code: 'ipc.invalidResponse', message: 'the answer to a scene press is not an object' },
        };
      } catch (error) {
        const failure = failureOf(error).error;
        return { ok: false, error: failure ?? { code: 'ipc.failed', message: String(error) } };
      }
    },
    async canvasPresence(viewId, rect, dpr) {
      await invoke('canvas_presence', { viewId, rect, dpr });
    },
    onAgentInput(handler) {
      return transport.listen('agent-input', (payload) => {
        try {
          const v = decode(payload);
          if (typeof v !== 'object' || v === null) return;
          const o = v as Record<string, unknown>;
          const req = o['request'];
          if (typeof o['requestId'] !== 'number' || typeof o['viewId'] !== 'string') return;
          if (typeof o['generation'] !== 'number') return;
          if (typeof req !== 'object' || req === null) return;
          handler({
            requestId: o['requestId'],
            viewId: o['viewId'],
            generation: o['generation'],
            request: req as Record<string, unknown>,
          });
        } catch {
          // A malformed message can only come from a version mismatch; it is dropped (the agent's call times out).
        }
      });
    },
    async canvasLoad(drawingId, bucket, outline = false, fastPencil = false, part = 'all', skin) {
      if (!transport.invokeBinary) throw new Error('ipc.unsupported: this transport has no binary commands');
      return transport.invokeBinary('canvas_load', {
        json: stringifyWireJson({ drawingId, bucket, outline, fastPencil, part, ...(skin ?? {}) }),
      });
    },
    async canvasImage(image, maxSide) {
      if (!transport.invokeBinary) throw new Error('ipc.unsupported: this transport has no binary commands');
      return transport.invokeBinary('canvas_image', { json: stringifyWireJson({ image, maxSide }) });
    },
    async canvasSkin(elementId, stamp, viewId = 'cameraView') {
      if (!transport.invokeBinary) throw new Error('ipc.unsupported: this transport has no binary commands');
      return transport.invokeBinary('canvas_skin', { json: stringifyWireJson({ elementId, stamp, viewId }) });
    },
    async canvasPicture(request) {
      if (!transport.invokeBinary) throw new Error('ipc.unsupported: this transport has no binary commands');
      return transport.invokeBinary('canvas_picture', { json: stringifyWireJson(request) });
    },
    async previewPicture(request) {
      if (!transport.invokeBinary) throw new Error('ipc.unsupported: this transport has no binary commands');
      return transport.invokeBinary('preview_picture', { json: stringifyWireJson(request) });
    },
    async canvasParticles(request) {
      if (!transport.invokeBinary) throw new Error('ipc.unsupported: this transport has no binary commands');
      return transport.invokeBinary('canvas_particles', { json: stringifyWireJson(request) });
    },
    async canvasSprites(request) {
      if (!transport.invokeBinary) throw new Error('ipc.unsupported: this transport has no binary commands');
      return transport.invokeBinary('canvas_sprites', { json: stringifyWireJson(request) });
    },
    onEvent(handler) {
      // Each listener is told of every event; the notice counts once, at the first of them.
      const left = (seq: number, g: unknown) => {
        const notice = `${typeof g === 'number' ? String(g) : ''}/${String(seq)}`;
        if (notice === leftAt) return;
        leftAt = notice;
        projectLeft();
      };
      return transport.listen(ENGINE_EVENT, (payload) => {
        try {
          const v = decode(payload);
          if (typeof v !== 'object' || v === null) return;
          const o = v as Record<string, unknown>;
          if (typeof o['seq'] !== 'number' || typeof o['name'] !== 'string') return;
          const g = o['generation'];
          if (o['name'] === 'project.opened' || o['name'] === 'project.closed') left(o['seq'], g);
          handler({
            seq: o['seq'],
            name: o['name'],
            payload: o['payload'],
            ...(typeof g === 'number' ? { generation: g } : {}),
          });
        } catch {
          // A malformed event can only come from a version mismatch; it is dropped.
        }
      });
    },
  };
}
