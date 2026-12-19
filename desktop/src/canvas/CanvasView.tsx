// The interactive canvas of a Drawing or Camera view window (M4 C4.2b, C4.3b; design notes 1 and 2, camera-view note
// §6). One per window (D-7a): its own model (the pull loop), back end and frame loop. The canvas follows the kernel:
// the composition from `canvas_scene` (its `viewType` decides which view it draws), geometry from `canvas_load`, the
// drawing mapping from `shell.view` (Drawing view) and `draw.viewMapping.get` (both views), the Camera view's
// occurrence matrices and overlays from the scene answer (it never derives a mapping or a projection: CV3).
//
// The element's `data-tt-value` carries what the canvas shows (back end, generation, each resident drawing and its
// revision), so the UI tree (`inspect_ui`) and the running-application tests can check it.

import { useContext, useEffect, useRef, useState } from 'react';

import { EFFECT_HELD_EVENT, EFFECT_HOLDING_EVENT, type EffectHeldNotice } from '../effects/heldEffect';
import { GENERATION_EVENT, type AgentInput, type EngineApi } from '../ipc';
import { refusalOf } from '../ipc/engine';
import { stringifyWireJson } from '../ipc/wireJson';
import { bucketOf } from './bucket';
import {
  apply,
  compose,
  gridGeometry,
  IDENTITY,
  invert,
  mapTris,
  scaleOf,
  ViewTris,
  type Affine,
  type AnchorTris,
} from './geometry';
import {
  ACCENT,
  GestureCollector,
  drawsInk,
  gestureOverlay,
  gestureWay,
  gestureRecord,
  heldBy,
  heldTool,
  type DomSample,
  type HeldBy,
  type OverlayStyle,
  type WireEvent,
} from './input';
import { selectBackend, startingBackend, startRenderer } from './backend';
import type { BackendKind } from './renderer';
import { fingerprint, HEIGHT as MEASURE_H, measureBackends, WIDTH as MEASURE_W } from './selftest';
import { createWebGL2, toDevicePixels } from './webgl2';
import { createWebGPU } from './webgpu';
import { canvasLaunch } from './launch';
import { cameraGridMatrix, cameraOverlay } from './cameraOverlay';
import { OrthoOverlayBuilder, type OrthoBuilt } from './overlayBuilder';
import { overlayToView, stagingTris } from './sceneOverlay';
import { fillHandles, fillOverlay, fillPreviewOf } from './fillMapping';
import { objectTag } from './fillPaint';
import { TextureCache } from './textureCache';
import { isMotionPointGrab, LatestAsk, motionPreviewTris } from './motionPreview';
import {
  BoneFeed,
  bonePreviewOf,
  isBoneGrab,
  withBonePreview,
  type BoneAskAt,
  type BonePreview,
} from './bonePreview';
import {
  isRecordPress,
  recordDotsOf,
  recordDotsTris,
  recordFrameBackTo,
  recordFrameFollow,
  recordSamples,
  type RecordFrame,
  type RecordSample,
} from './recordDots';
import { setRecordingHeld } from './recordingHold';
import { madeNodeCurrent, selectedMotionPoint, showPropertiesPage } from '../panels/propertiesPage';
import { PATH_PREVIEW_EVENT } from '../panels/MotionPointPage';
import { sceneFrameParts } from './sceneParts';
import { boneToolUnavailable, pressIgnored, sceneCursor } from './sceneCursor';
import { rotateHandleOf } from './sceneStaging';
import { activeViewOf } from './activeView';
import { decodeDrawing } from './format';
import {
  answerMadeStep,
  answerRevision,
  drawnInView,
  GestureLifecycle,
  type ClearAt,
  type CommitAnswer,
  type GestureToken,
  type GestureView,
} from './gestureLifecycle';
import { gestureOrder } from './gestureOrder';
import { drawingPreview, grabberPreview } from './preview';
import { carriedIn } from './carried';
import { sceneDragPreview } from './sceneDragPreview';
import { heldShadow, isShadowGrab, shadowCursor, withHeldShadow, type HeldShadow } from './shadowDrag';
import { CanvasMetrics } from './metrics';
import { CanvasModel } from './model';
import { skinNotice, type Matrix, type Scene } from './scene';
import { ContextMenu } from '../shell/ContextMenu';
import { MessagesContext } from '../shell/messagesApi';
import { useActions } from '../shell/actionsApi';
import { isTextEntry } from '../shell/windowHooks';
import { menuAt, type MenuAt } from '../shell/contextMenuModel';
import { isMac } from '../keys/sequence';
import { sceneFamilyChosen } from './toolFamily';
import { DRAWING_MENU, fillMappingItems, sceneMenu } from './viewMenus';
import { selectionCursor, selectionOverlay, type SelectionOverlay } from './selection';
import {
  CLICK_SLOP_PX,
  contourCursor,
  contourHitAt,
  contourOverlay,
  contourPreview,
  drawContourPreview,
  drawingDelta,
  type ContourOverlay,
  type ContourPress,
} from './contour';
import {
  toolBoxCursor,
  toolBoxOverlay,
  toolHandleAt,
  toolPreview,
  type PreviewMap,
  type ToolPress,
} from './envelope';
import { editorPlace, textCursor, textOverlay } from './text';
import { TextEditor, type EditorSession } from './TextEditor';
import type { Renderer } from './renderer';
import {
  decodeEffectPicture,
  EffectFallback,
  pictureKey,
  type FallbackShown,
  type FallbackTick,
} from './effectFallback';
import { MAX_SCOPE_BYTES } from './scopes';
import { currentUnder } from './layers';
import { mappingReader } from './mappingRead';
import { gradientPreviews, previewSourceOf, withSolidPreviews } from './colourPreview';
import { useRenderProbe } from '../state/renderProbe';

export interface CanvasHandle {
  /** The overlay's triangles for the next frames (layer 9); `null` clears it. */
  setOverlay(t: ViewTris | null): void;
  /** The current drawing → view mapping. */
  mapping(): Affine;
  renderer(): Renderer | null;
  model(): CanvasModel | null;
}

/** How long the canvas must be quiet (no gesture, no redraw) before the back ends are measured (SI-136). */
const QUIET_MS = 30_000;
/** Two overlays as one (`a` under `b`); either may be absent. */
function combine(a: ViewTris | null, b: ViewTris | null): ViewTris | null {
  if (!a) return b;
  if (!b) return a;
  const t = new ViewTris();
  t.append(a);
  t.append(b);
  return t;
}

function asAffine(v: unknown): Affine | null {
  return Array.isArray(v) && v.length === 6 && v.every((x) => typeof x === 'number' && Number.isFinite(x))
    ? (v as unknown as Affine)
    : null;
}

/**
 * The mounted canvases of each view, each with its own presence report. The host knows which window shows a view only
 * from these reports, keyed by the view: when the dock re-creates a view's panel (a workspace switch) the new canvas can
 * mount before the old one unmounts, and the old one's "gone" would then wipe the new one's presence (CI run
 * 44401155529: "no window shows `drawingView`" with the Drawing view on screen). A canvas reports "gone" only when no
 * other canvas of its view is mounted; otherwise one that is reports itself again.
 */
const LIVE_CANVASES = new Map<string, Set<() => void>>();

function changedScene(payload: unknown): boolean {
  const changed = (payload as { changed?: unknown } | null)?.changed;
  return Array.isArray(changed) && changed.includes('scene');
}

/** A secondary press dragged farther than this (CSS pixels) opens no menu at its release (design note 1 §9). */
const MENU_DRAG_PX = 4;

/** The arrow keys' directions in view pixels (right, up): the answer's nudge vectors scale them (design note 4 §4). */
const NUDGE_KEYS: Readonly<Record<string, readonly [number, number]>> = {
  ArrowRight: [1, 0],
  ArrowLeft: [-1, 0],
  ArrowUp: [0, 1],
  ArrowDown: [0, -1],
};

/** The bone tools' handle kinds (form 1.9, R12), published in the summary. */
const BONE_HANDLES = new Set(['boneRoot', 'boneTip', 'zoneLength', 'zoneWidth', 'regionVertex']);

export function CanvasView({
  engine,
  viewId,
  viewType = null,
  onReady,
}: {
  engine: EngineApi;
  viewId: string;
  /** The window's type from `view.list` (the view panel's), used until the scene answer gives it. */
  viewType?: string | null;
  onReady?: (h: CanvasHandle | null) => void;
}) {
  useRenderProbe('CanvasView');
  const host = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  // The view's context menu (design note 1 §9): the family the view runs when it opened.
  const [menu, setMenu] = useState<{
    at: MenuAt;
    family: 'drawing' | 'scene';
    /** The scene view's selection when the menu opened: the scene items' targets (M6 C6.1b). */
    ids: readonly string[];
    /** The Edit Texture tool was active when the menu opened: its object, as the scene answer named it (or null). */
    fill?: { readonly drawingId: string; readonly objectId: string } | null;
  } | null>(null);
  const openMenu = useRef(setMenu);
  // The Text tool's editor (design note 5 §4): the session's caret place in this view, set from the frame loop.
  const [editor, setEditor] = useState<{ session: EditorSession; focused: boolean } | null>(null);
  // Form 1.9 (§19.2; F-93): the notice line of the view's skin entries, pending or cancelled.
  const [notice, setNotice] = useState<string | null>(null);
  const noticeRef = useRef<string | null>(null);
  // What is missing of the view's particles at its frame (docs/canvas-format.md §25.7).
  const [particlesNotice, setParticlesNotice] = useState<string | null>(null);
  const particlesNoticeRef = useRef<string | null>(null);
  // What the view shows of the scene's effects, when it does not draw them itself (M7 design note 5 §7.4).
  const [effectsLabel, setEffectsLabel] = useState<string | null>(null);
  const setEditorRef = useRef(setEditor);
  const editorKey = useRef('');
  // The frame loop's metrics and model version, for the editor's keystroke-to-glyph measure (design note 5 §8).
  const metricsRef = useRef<CanvasMetrics | null>(null);
  const modelVersion = useRef(0);
  const windowType = useRef(viewType);
  useEffect(() => {
    windowType.current = viewType;
  }, [viewType]);
  // A gesture refused because its target cannot be edited here is told on the status line (ruling D-81 item 3).
  const messages = useContext(MessagesContext);
  const messagesRef = useRef(messages);
  useEffect(() => {
    messagesRef.current = messages;
  }, [messages]);
  // The arrow keys' nudge runs its command through the one entry point (M6 C6.1b, design note 4 §4).
  const actions = useActions();
  const actionsRef = useRef(actions);
  useEffect(() => {
    actionsRef.current = actions;
  }, [actions]);

  useEffect(() => {
    const el = host.current;
    const canvas = canvasRef.current;
    if (!el || !canvas) return undefined;
    let renderer: Renderer | null = null;
    let model: CanvasModel | null = null;
    let textures: TextureCache | null = null;
    let d2v: Affine = IDENTITY;
    let size = { width: 0, height: 0 };
    let dpr = typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1;
    let overlay: ViewTris | null = null;
    // The overlay's ink on a drawing that stands under effects is drawn in its place (M7 design note 5 §7.5): `of`, the
    // overlay this is said of; `way`, the thin line over the view where an effect may hide it.
    let inkHeld: { of: ViewTris; way: ViewTris | null } | null = null;
    let inkDrawn: ViewTris | null = null;
    let standing: { of: Scene | null; under: boolean; hidden: boolean } | null = null;
    const stands = (sc: Scene | null) => {
      if (standing?.of !== sc) standing = { of: sc, ...currentUnder(sc) };
      return standing;
    };
    /** The feedback of the gesture whose points these are, as the kernel will read it: the drawing tool in use with what
     *  the press held, or a scene tool's rubber band once the press is known to have grabbed nothing. */
    const gestureDrawn = (points: readonly [number, number][], by: HeldBy | null, named?: string) => {
      const vt = model?.scene?.viewType ?? windowType.current;
      const sceneTools = (vt === 'camera' && sceneFamily) || vt === 'top' || vt === 'side';
      const band =
        pressGrab?.['kind'] === 'empty' && (pressTool === 'scene:select' || pressTool === 'scene:transform');
      const tool = sceneTools ? (band ? 'select' : '') : by ? heldTool(named ?? style.tool, by) : style.tool;
      const drawn: OverlayStyle = {
        tool,
        ink: style.ink,
        size: inkSize(tool),
        map: d2v,
        constrain: by?.constrain ?? false,
        alternate: !sceneTools && (by?.alternate ?? false),
      };
      overlay = gestureOverlay(points, drawn);
      inkHeld =
        overlay && drawsInk(tool)
          ? { of: overlay, way: stands(model?.scene ?? null).hidden ? gestureWay(points, drawn) : null }
          : null;
    };
    // The Motion tool's drag preview (design note 10 §4): the dragged point's path, drawn over the view until the drag
    // ends (the commit's trip brings the committed scene first, F-75); one read in flight, the newest position wins.
    let motionOverlay: ViewTris | null = null;
    let motionAsk: LatestAsk<[number, number], unknown> | null = null;
    // The motion point page's TCB drag (design note 10 §4): the same path preview, asked with the slider's value.
    let pageAsk: LatestAsk<Record<string, unknown>, unknown> | null = null;
    // The Record tool's dots (design note 10 §6): one per frame the release would key, read with the samples so far.
    let recordOverlay: ViewTris | null = null;
    let recordAsk: LatestAsk<RecordSample[], unknown> | null = null;
    // A bone tool's drag (design note 13 §11; ruling F-131 item 1): the bone overlay, its furniture and the held skins
    // follow the pointer through `scene_bone_preview`, one read in flight, the newest point wins; dropped with the
    // preview (Escape restores the answer's state; a release keeps it until the committed answer is drawn).
    let bonePreview: BonePreview | null = null;
    let boneAsk: LatestAsk<BoneAskAt, unknown> | null = null;
    // The Edit Texture tool's drag (M7 design note 3 §6): the manipulator follows the pointer through `fill_preview`,
    // the release's own command as a dry run, one read in flight, the newest point wins. The held matrix is drawn until
    // the committed answer is (Escape restores the answer's); the release asks once more at its own point, so the held
    // manipulator is the released one.
    // The object's fill is drawn through the held matrix too, in this view (§6.1): `fillHeldShown` is what the renderer
    // was last told.
    let fillHeld: Matrix | null = null;
    let fillHeldShown: Matrix | null = null;
    // A Drop Shadow's handle is held (M7 design note 5 §6): the picture's shadow and its handles through the held
    // matrix, until the frame that has the commit. `shadowShown` is the scene with it, made once a move.
    let shadowHeld: HeldShadow | null = null;
    let shadowShown: { of: Scene; held: HeldShadow; scene: Scene } | null = null;
    const withShadow = (sc: Scene): Scene => {
      if (!shadowHeld) return sc;
      const last = shadowShown;
      if (last?.of === sc && last.held === shadowHeld) return last.scene;
      const scene = withHeldShadow(sc, shadowHeld);
      shadowShown = { of: sc, held: shadowHeld, scene };
      return scene;
    };
    let fillAsk: LatestAsk<{ x: number; y: number; samples: [number, number][] }, unknown> | null = null;
    // Ruling F-102 item 3 (05 line 1049: "the current frame advances as frames are captured"): while a recording is held
    // the current frame follows the dots read's newest frame (view state, `timeline.currentFrame.set`, no step; the
    // press keeps its own start frame for the dots and the release). `start` is the press's frame (the first dot's);
    // a cancelled or refused recording puts it back. Null: no recording moved the frame.
    let recordFrame: RecordFrame | null = null;
    const recordFrameBack = () => {
      const back = recordFrameBackTo(recordFrame);
      recordFrame = null;
      if (back !== null)
        void engine.run('timeline.currentFrame.set', { frame: back }).done.catch(() => undefined);
    };
    // D-53 (C43B-R4-01; preview note PV5): the view the current gesture was made in. Its preview and overlay are drawn
    // only there, with that view's mapping: not under the Camera type after a Drawing-type press, again on return.
    let owner: GestureView | null = null;
    let viewVersion = 1;
    let drawnVersion = -1;
    let drawnView = -1;
    let grid: ViewTris | null = null;
    // The selection overlay (layer 9; frame-loop note §7): rebuilt when the selection, the mapping or the tool changed.
    let selection: SelectionOverlay = selectionOverlay(null, null, '', IDENTITY);
    let selectionKey = '';
    let lastColours: unknown = null;
    // The colour editor's preview (M7 design note 3 §4.2): the relayed pending values drawn in place of the committed
    // ones; a change of the previews redraws the static layer once.
    const colourPreviews = previewSourceOf(engine);
    let lastPreviews = -1;
    // Frames that applied new colours or colour previews (M7 C7.1b; the window measure's "drawn" marker).
    let coloursDrawn = 0;
    let previewRedraw = false;
    // The view's effects: drawn from the kernel's tree, or the final renderer's picture (M7 design note 5 §7.4).
    const effects = new EffectFallback(
      async () => {
        if (!engine.canvasPicture) throw new Error('this window cannot ask for it');
        const p = decodeEffectPicture(
          await engine.canvasPicture({ viewId, width: canvas.width, height: canvas.height, scale: dpr }),
        );
        if (p.generation !== BigInt(engine.generation())) throw new Error('the engine was restarted');
        return p;
      },
      (e) => {
        const r = refusalOf(e);
        return r.code === 'canvas.stale' ? null : r.message;
      },
    );
    let effectsShown: FallbackShown | null = null;
    /** A page holds a value the kernel has not answered, or has and the scene shown was asked for before. */
    let heldWaits = false;
    let heldBehind = false;
    let timelinePlays = false;
    // The Camera view (camera-view note §6): the scene tool and family (SI-148, SI-152: a new session runs the scene
    // tools, Select), the active view for click-to-activate (V9), the drawing mapping asked again per scene revision.
    let sceneTool = 'select';
    // The family chosen last in this window, even before this canvas mounted (SI-148).
    let sceneFamily = sceneFamilyChosen();
    // Where a secondary press went down (design note 1 §9); the menu opens at its release unless it was dragged.
    let secondary: { x: number; y: number } | null = null;
    /** The secondary press ended a held gesture: the menu event that follows it opens none. */
    let menuSpent = false;
    const mac = isMac();
    let activeView: string | null = null;
    let mappedAnswer = -1;
    let cameraShown: ReturnType<typeof cameraOverlay>['shown'] | null = null;
    // The live transform preview (preview note 8): the drag's press, the kind of preview it takes, its view-pixel
    // affine, and the selection's two overlay parts (only the selection moves with it). The staging selection's ids
    // name the Camera-view occurrences that move.
    let selectedIds: ReadonlySet<string> = new Set();
    let press: {
      p: [number, number];
      constrain: boolean;
      alternate: boolean;
      tempSelect: boolean;
      /** The temporary pan (Space held at the press, 01 line 831, 02 line 660): the drag pans, whatever the tool. */
      pan: boolean;
    } | null = null;
    // The temporary-pan key (Space) held (01 line 831: holding Space gives the temporary pan tool, in every view, 05 line
    // 304); not while typing in a field.
    let spaceHeld = false;
    let previewKind: 'scene' | 'drawing' | 'grab' | 'contour' | 'envelope' | 'reposition' | 'fill' | null =
      null;
    // Perspective and Reposition All (design note 4 §2, §6): the press on the scene answer's `toolBox`, the press
    // mapping, and the drag's map in drawing units.
    let toolPress: (ToolPress & { d2v: Affine; locked: boolean }) | null = null;
    let toolMap: PreviewMap | null = null;
    let toolShown: { tool: string; locked: boolean; handles: number } | null = null;
    // The Edit Texture manipulator's handles as drawn, in view pixels (where the window measure presses one).
    let fillShown: [number, number][] | null = null;
    let hoverAt: [number, number] | null = null;
    // The Contour Editor (design note 3 §4, §6): its overlay from the scene answer's `contours`, the press's target and
    // mapping, and the last preview's changed anchors in view pixels (for the e2e, PV2) and recomputed segments.
    let contourShown: ContourOverlay['shown'] | null = null;
    let contourPress: (ContourPress & { d2v: Affine; dragged: boolean }) | null = null;
    let contourDrawn: { anchors: [number, number][]; segments: number } | null = null;
    let preview: Affine | null = null;
    let overlayParts: { frame: ViewTris | null; selection: ViewTris | null } = {
      frame: null,
      selection: null,
    };
    // The Top and Side views' overlay, built incrementally (ruling F-40 step 2; design note 4 §8.2): an item an answer
    // left as it was keeps its triangles.
    const orthoBuilder = new OrthoOverlayBuilder();
    let orthoAsked = '';
    // Its still part, anchored in plane units and drawn through the answer's mapping by the GPU (form 1.5, canvas
    // format §14.3): a pan or a zoom within the bucket keeps the same triangles. Null outside Top and Side.
    let anchoredStill: { tris: AnchorTris; planeToView: Affine } | null = null;
    // F-75: this view's registration in the window's commit trip (removed when the view closes).
    let unregisterTrip: (() => void) | undefined;
    // The Drawing view's Select preview draws the current drawing as its rest and its selected objects, two payloads
    // loaded at the press (preview note §3); `ready` counts the parts resident.
    let parts: { drawingId: string; rest: string; selection: string; ready: number } | null = null;
    let summary = '';
    // What the summary was built from: it is rebuilt only when one of these changed (a 1,000-drawing summary
    // stringified every frame cost milliseconds per frame).
    let summaryKey = '';
    let raf = 0;
    let stopped = false;
    // Measurements (`--canvas-metrics`; plan §6, D-5): published in the summary at most twice a second.
    const launch = canvasLaunch();
    const metrics = launch.metrics ? new CanvasMetrics() : null;
    metricsRef.current = metrics;
    let metricsAt = 0;
    let fallback: string | null = null;
    // Input (design note 2 §2 and §6): one gesture at a time; its overlay stays until the committed revision is drawn.
    const collector = new GestureCollector(viewId);
    let style: OverlayStyle = { tool: 'select', ink: ACCENT, size: null };
    let penSizes = { brush: 3, eraser: 10 };
    let currentColour: string | null = null;
    let lastGesture: { status: string; code?: string } | null = null;
    // The user's gesture in progress or last released (C43B-R1S-06): its commit's answer acts only while it is current.
    let gestureToken: GestureToken | null = null;
    // The last committed gesture's record (C42B-R1-03; SI-141 item 9), as JSON text: written once per commit and
    // spliced into the summary, so a long gesture is not serialised again every frame.
    let lastRecord = '';
    // The fixed thickness of the tools that have one (02 §13.2); without it the pen's greatest size.
    let fixedThickness: { tool: string; thickness: number | null } = { tool: '', thickness: null };
    let thicknessAsked = 0;
    const SHAPES = ['pencil', 'polyline', 'rectangle', 'ellipse', 'line'];
    /** A tool's ink width in the drawing's units: what the kernel will draw it with (`gesture::thickness`). Its width in
     *  the view is `gestureOverlay`'s, from the mapping the points have. */
    const inkSize = (tool: string): number | null => {
      const fixed = SHAPES.includes(tool) && fixedThickness.tool === tool ? fixedThickness.thickness : null;
      const size =
        tool === 'eraser'
          ? penSizes.eraser
          : tool === 'brush' || SHAPES.includes(tool)
            ? penSizes.brush
            : null;
      return size === null ? null : (fixed ?? size);
    };
    const refreshStyle = () => {
      const tool = style.tool;
      // The current colour from `colour.current.changed`, else the scene answer's (a canvas that mounts after it was
      // chosen; D-85 item 2).
      const colourId = currentColour ?? model?.scene?.currentColour ?? null;
      const ink = (colourId ? model?.scene?.colours[colourId] : undefined) ?? ACCENT;
      style = { tool, ink, size: inkSize(tool) };
    };
    const refreshSceneTool = () => {
      void engine
        .run('anim.tool.get', {})
        .done.then((env) => {
          const t = (env.result as Record<string, unknown> | undefined)?.['tool'];
          if (typeof t === 'string') sceneTool = t;
          viewVersion++;
        })
        .catch(() => undefined);
    };
    const refreshActiveView = () => {
      void engine
        .run('app.state.get', {})
        .done.then((env) => {
          activeView = activeViewOf(env.result);
        })
        .catch(() => undefined);
    };
    const refreshTool = () => {
      void engine.run('tool.active.get', {}).done.then((env) => {
        const id = (env.result as Record<string, unknown> | undefined)?.['toolId'];
        if (typeof id === 'string' && id !== style.tool) {
          // Another tool discards a pending multi-click gesture (a Polyline between its clicks).
          if (!collector.pressed) cancelGesture();
          style = { ...style, tool: id };
        }
        collector.multi = style.tool === 'polyline';
        refreshStyle();
        const tool = style.tool;
        // The newest question's answer holds: reads may answer out of order.
        const asked = ++thicknessAsked;
        if (!SHAPES.includes(tool)) return;
        void engine
          .run('tool.options.get', { toolId: tool })
          .done.then((got) => {
            if (asked !== thicknessAsked) return;
            const o = (got.result as { options?: Record<string, unknown> } | undefined)?.options;
            const t = o?.['thicknessSource'] === 'fixed' ? o['thickness'] : null;
            fixedThickness = { tool, thickness: typeof t === 'number' ? t : null };
            refreshStyle();
          })
          .catch(() => undefined);
      });
      void engine.run('tool.pen.list', {}).done.then((env) => {
        const r = env.result as
          | {
              pens?: { penId: string; maxSize?: number }[];
              currentBrushPenId?: string;
              currentEraserPenId?: string;
            }
          | undefined;
        const size = (id?: string) => r?.pens?.find((p) => p.penId === id)?.maxSize;
        penSizes = {
          brush: size(r?.currentBrushPenId) ?? penSizes.brush,
          eraser: size(r?.currentEraserPenId) ?? penSizes.eraser,
        };
        refreshStyle();
      });
    };
    // Agent gestures routed to this window (design note 2 §6; P1, P2): one at a time, played through the overlay, then
    // committed unchanged through gesture_commit with their request id; a user press aborts the one playing.
    const agentQueue: AgentInput[] = [];
    let playing: {
      input: AgentInput;
      shown: number;
      points: [number, number][];
      token: GestureToken;
    } | null = null;
    // The engine generation this window follows (D-7b): input of another generation is never played or committed.
    // Each gesture is tagged by gesture and generation (C43B-R1S-06): a commit's answer clears the overlay and preview
    // only while its gesture is the current one; a new generation and unmounting drop the preview's resources at once.
    const life = new GestureLifecycle(engine.generation(), () => {
      overlay = null;
      endPreview();
    });
    const reportPresence = (present: boolean) => {
      if (!present && (LIVE_CANVASES.get(viewId)?.size ?? 0) > 0) {
        // Another canvas of this view is mounted: it reports itself instead of this one's "gone".
        LIVE_CANVASES.get(viewId)?.values().next().value?.();
        return;
      }
      const r = canvas.getBoundingClientRect();
      void engine
        .canvasPresence(
          viewId,
          present ? { x: r.left, y: r.top, w: r.width, h: r.height } : null,
          window.devicePixelRatio || 1,
        )
        .catch(() => undefined);
    };
    // The modal state and the commits go out in order: an end is never overtaken by the start before it
    // (C42B-R2-03), and a gesture's end follows its commit's answer (SI-157).
    const order = gestureOrder(engine);
    /** The tool a gesture of this view is made with: in a Camera view running the scene family, the scene tool
     *  (05 §5.0); otherwise the drawing tool. */
    const viewNow = (): GestureView => {
      const sc = model?.scene ?? null;
      if (sc?.viewType === 'camera') return { viewType: 'camera', mapping: sc.camera?.cameraToView ?? null };
      return { viewType: sc?.viewType ?? null, mapping: d2v };
    };
    const actingTool = () => (model?.scene?.viewType === 'camera' && sceneFamily ? sceneTool : style.tool);
    /** The Edit Texture tool acts in a Drawing view and in a Camera view running the drawing tools (design note 3 §6). */
    const editTextureActive = () => {
      const vt = model?.scene?.viewType ?? windowType.current;
      return style.tool === 'editTexture' && (vt === 'drawing' || (vt === 'camera' && !sceneFamily));
    };
    const reportGesture = (on: boolean) => {
      order.report(on ? { kind: 'gesture', title: actingTool() } : null);
    };
    const dropParts = () => {
      if (parts && textures) {
        textures.drop(parts.rest);
        textures.drop(parts.selection);
      }
      parts = null;
    };
    const endPreview = () => {
      setRecordingHeld(false);
      if (preview || contourDrawn) viewVersion++;
      preview = null;
      previewKind = null;
      press = null;
      contourPress = null;
      contourDrawn = null;
      if (toolMap) viewVersion++;
      toolPress = null;
      toolMap = null;
      dropParts();
      motionAsk?.stop();
      motionAsk = null;
      if (motionOverlay) viewVersion++;
      motionOverlay = null;
      recordAsk?.stop();
      recordAsk = null;
      if (recordOverlay) viewVersion++;
      recordOverlay = null;
      boneAsk?.stop();
      boneAsk = null;
      if (bonePreview) {
        bonePreview = null;
        model?.previewSkins(null);
        viewVersion++;
      }
      fillAsk?.stop();
      fillAsk = null;
      if (fillHeld) viewVersion++;
      fillHeld = null;
      if (shadowHeld) viewVersion++;
      shadowHeld = null;
      shadowShown = null;
    };
    /** Perspective or Reposition All runs in this view now (in the Camera view, the drawing family). */
    const boxTool = (): 'perspective' | 'repositionAll' | null =>
      (style.tool === 'perspective' || style.tool === 'repositionAll') &&
      !(model?.scene?.viewType === 'camera' && sceneFamily)
        ? style.tool
        : null;
    /** The Contour Editor runs in this view now: its tool is active and, in the Camera view, the drawing family. */
    const contourActive = () =>
      style.tool === 'contourEditor' && !(model?.scene?.viewType === 'camera' && sceneFamily);
    /** Loads the current drawing's two parts at its scene revision (preview note §3). The Select preview needs the
     *  selection's bounds; Perspective's box is the kernel's (`toolBox`), and the Camera view's scene carries no
     *  Drawing-view selection. */
    const loadParts = (needBounds = true) => {
      const m = model;
      const e = m?.scene?.entries.find((x) => x.role === 'current' && !x.outline);
      if (!m || !e || (needBounds && !m.scene?.selection?.bounds)) return;
      const mine = {
        drawingId: e.drawingId,
        rest: `${e.drawingId}#rest`,
        selection: `${e.drawingId}#selection`,
        ready: 0,
      };
      parts = mine;
      const generation = BigInt(engine.generation());
      for (const [part, key] of [
        ['rest', mine.rest],
        ['selection', mine.selection],
      ] as const) {
        void engine
          .canvasLoad(e.drawingId, m.currentBucket, false, m.fastPencil, part)
          .then((bytes) => {
            // Only for the drag that asked, at the revision and generation shown (T1, T6).
            if (parts !== mine || !textures) return;
            const d = decodeDrawing(bytes);
            if (d.rev !== e.rev || d.generation !== generation) return;
            textures.upload(key, d);
            mine.ready++;
            viewVersion++;
          })
          .catch(() => undefined);
      }
    };
    /** A scene view's press, recorded by the kernel (`scene_gesture`, design note 2 §7; M6 C6.1b): its grab id, or
     *  null when the press was refused. The release's commit carries it; Escape and a lost capture drop it. */
    let scenePress: Promise<number | null> | null = null;
    /** What the press grabbed, as the kernel answered it (`{kind, pegId?, childId?, ...}`): an arm's or a ghost's drag
     *  previews the elements it moves, not the selection (design note 4 §3.2; M6 C6.1b). */
    let pressGrab: Record<string, unknown> | null = null;
    /** The tool the press acts with, as the kernel answered it (`scene:record` for a recording). */
    let pressTool: unknown = null;
    /** The gesture in progress moves the view and has no feedback of its own. */
    let navigates = false;
    /** The newest place of the pressed pointer, for a press whose answer is still to come. */
    let movedTo: [number, number] | null = null;
    /** The elements the preview moves when they are not the selection (an arm's peg's children, a ghost's child). */
    let previewElements: ReadonlySet<string> | null = null;
    /** The peg whose arm is dragged: what it carries goes along. */
    let previewNode: string | null = null;
    /** Drops the press's grab; resolves once the abort has answered (at once with no grab). */
    const dropScenePress = (lost = false): Promise<void> => {
      const pending = scenePress;
      scenePress = null;
      const tool = actingTool();
      return (pending ?? Promise.resolve(null)).then(async (grabId) => {
        if (grabId === null) return;
        // A lost capture asks what the release would have (ruling F-45 item 1, C61B-R1S-01): a target changed meanwhile
        // shows the `gesture.targetChanged` line; nothing is sent either way. Escape is the person's own cancel.
        const a = await engine.sceneGesture({ phase: 'abort', grabId, ...(lost ? { check: true } : {}) });
        if (lost && !a.ok) messagesRef.current?.refused(a.error, `tool:${tool}`);
      });
    };
    /** Ends the gesture in progress: Escape and a restart cancel it (`cancelGesture`), a lost capture asks first what
     *  the release would have (`loseGesture`, ruling F-45 item 1). */
    const endGesture = (lost: boolean) => {
      const dropped = dropScenePress(lost);
      setRecordingHeld(false);
      if (collector.cancel()) {
        overlay = null;
        // Escape restores the state before the drag (05 line 399; PV1): the preview is dropped, nothing was sent; a
        // recording's advanced frame goes back (F-102 item 3).
        endPreview();
        recordFrameBack();
        // A lost capture ends the modal state only once its checked abort has answered (ruling F-51, as a commit's
        // end follows its answer, SI-157): an agent change waiting on the gesture runs after the comparison.
        if (lost) order.endAfter(dropped.catch(() => undefined));
        else reportGesture(false);
      }
    };
    const loseGesture = () => {
      endGesture(true);
    };
    const cancelGesture = () => {
      endGesture(false);
    };
    const refreshSelectedIds = () => {
      void engine
        .run('edit.selection.get', { context: 'staging' })
        .done.then((env) => {
          const ids = (env.result as Record<string, unknown> | undefined)?.['ids'];
          if (Array.isArray(ids))
            selectedIds = new Set(ids.filter((x): x is string => typeof x === 'string'));
        })
        .catch(() => undefined);
    };
    // D-7b: a new engine generation discards every gesture in progress, the user's and the agent's (playing or
    // queued), with nothing committed; the host has already answered the agent's calls (the SI-120 refusal). Run on
    // the first event of the new generation and when the window adopts it, whichever comes first.
    const dropGestures = () => {
      cancelGesture();
      if (playing) reportGesture(false);
      playing = null;
      agentQueue.splice(0);
    };
    const adoptGeneration = (generation: number) => {
      if (generation === life.generation) return;
      dropGestures();
      // Discards the overlay and the preview with its parts even after the release, while a commit is unanswered.
      life.adopt(generation);
      // The scene and the final renderer's picture are the old engine's: the new one may answer the same revision with
      // other content (ruling G-51 item 3).
      model?.setGeneration(generation);
      effects.forget();
    };

    // The display preferences the canvas honours (01 §7.2, 06 §6.9): `display.antiAliasing` and
    // `display.smoothToolOverlays` live; `display.fastPencilRendering` at the next start (its "restart").
    const DISPLAY_PREFS = [
      'display.antiAliasing',
      'display.smoothToolOverlays',
      'display.smoothBitmaps',
      'display.bitmapPreviewMaxSize',
    ];
    const refreshDisplayPrefs = () => {
      void engine
        .run('prefs.get', { keys: DISPLAY_PREFS })
        .done.then((env) => {
          const values = (env.result as { values?: Record<string, unknown> } | undefined)?.values ?? {};
          const aa = values['display.antiAliasing'];
          const smooth = values['display.smoothToolOverlays'];
          if (!renderer) return;
          if (typeof aa === 'boolean') renderer.setAntialias(aa);
          if (typeof smooth === 'boolean') renderer.setSmoothOverlays(smooth);
          const smoothImages = values['display.smoothBitmaps'];
          if (typeof smoothImages === 'boolean') renderer.setSmoothImages(smoothImages);
          const side = values['display.bitmapPreviewMaxSize'];
          if (typeof side === 'number') textures?.setPreferred(side);
          viewVersion++;
        })
        .catch(() => undefined);
    };
    // Overlay buffering (06 §6.9; M7 design note 5 §5.4): off, every drawn frame draws the picture under the overlay
    // again. Not a preference key, so it has its own read and its own event.
    let overlayBuffering = true;
    const refreshOverlayBuffering = () => {
      void engine
        .run('fx.renderer.options.get', {})
        .done.then((env) => {
          const values = (env.result as { values?: Record<string, unknown> } | undefined)?.values;
          if (typeof values?.['overlayBuffering'] === 'boolean')
            overlayBuffering = values['overlayBuffering'];
        })
        .catch(() => undefined);
    };
    // Reads answered out of order (the D-89 rule; macOS byte gate, run 45082297045): the mapping read at mount can answer
    // after the read that followed the canvas's size report, leaving the canvas on the old size's mapping until the next
    // view change. Only the newest read's answer applies (`mappingReader`).
    const refreshMapping = mappingReader(
      () =>
        engine
          .run('draw.viewMapping.get', { view: viewId })
          .done.then((env) =>
            asAffine((env.result as Record<string, unknown> | undefined)?.['drawingToView']),
          ),
      (m) => {
        d2v = m;
        viewVersion++;
        model?.setBucket(bucketOf(scaleOf(m)));
        refreshStyle();
      },
      () => !stopped,
    );

    // The back end (ADR-0007 rule set step 1; SI-136, SI-140): the launch flag, else the user's override
    // (`display.canvasBackend`), else this machine's measured selection, else WebGL2. Without an override or a
    // measurement for this machine (GPU, driver, webview), both back ends are measured once the canvas has been quiet
    // for a while, and the selection applies at the next start.
    let lastActivity = performance.now();
    let measureTimer: ReturnType<typeof setInterval> | null = null;
    const scheduleMeasurement = (fp: string) => {
      measureTimer = setInterval(() => {
        if (stopped || document.hidden || performance.now() - lastActivity < QUIET_MS) return;
        if (measureTimer) clearInterval(measureTimer);
        measureTimer = null;
        const start = async (kind: BackendKind) => {
          const c = document.createElement('canvas');
          c.width = MEASURE_W;
          c.height = MEASURE_H;
          return kind === 'webgpu' ? createWebGPU(c) : createWebGL2(c);
        };
        const env = {
          now: () => performance.now(),
          yieldFrame: () => new Promise<void>((r) => setTimeout(r, 0)),
        };
        void measureBackends(start, env).then((m) => {
          const selected = selectBackend(m) ?? '';
          const value = { fingerprint: fp, selected, cells: JSON.stringify(m) };
          void engine
            .run('prefs.set', { values: { 'display.canvasBackendMeasured': value } })
            .done.catch(() => undefined);
        });
      }, 1000);
    };
    const decide = async (): Promise<{ want: BackendKind; measure: string | null }> => {
      const env = await engine.run('prefs.get', {
        keys: ['display.canvasBackend', 'display.canvasBackendMeasured'],
      }).done;
      const values = (env.result as { values?: Record<string, unknown> } | undefined)?.values ?? {};
      const pref = values['display.canvasBackend'];
      const measured = values['display.canvasBackendMeasured'] as Record<string, unknown> | undefined;
      const fp = await fingerprint();
      const override = launch.backend ?? (pref === 'webgpu' || pref === 'webgl2' ? pref : null);
      const sameMachine = measured?.['fingerprint'] === fp;
      const sel = measured?.['selected'];
      const selected = sameMachine && (sel === 'webgpu' || sel === 'webgl2') ? sel : null;
      // An inconclusive measurement of this machine is not repeated until it changes (SI-136).
      return {
        want: startingBackend(override, selected),
        measure: override === null && !sameMachine ? fp : null,
      };
    };
    void decide()
      .catch(() => ({ want: startingBackend(launch.backend, null), measure: null }))
      .then(async ({ want, measure }) => {
        const started = await startRenderer(canvas, want);
        if (measure !== null) scheduleMeasurement(measure);
        return started;
      })
      .then((started) => {
        if (stopped) {
          started.renderer.destroy();
          return;
        }
        renderer = started.renderer;
        fallback = started.fallback;
        // The drawings' textures come and go with them (M7 design note 3 §6.1).
        textures = new TextureCache(
          started.renderer,
          (image, side) =>
            engine.canvasImage?.(image, side) ?? Promise.reject(new Error('no canvas_image in this host')),
          () => {
            viewVersion++;
          },
        );
        model = new CanvasModel(viewId, engine, textures, { now: () => performance.now() });
        model.setGeneration(engine.generation());
        // The first answer of another project (ruling G-47 item 1): what is held or waited for is the old one's.
        model.onProject = () => {
          dropGestures();
          life.leave();
          effects.forget();
        };
        {
          // F-75 (design note 4 §8.5): the window's commit, undo and redo bring this view's scene back in their trip.
          const own = model;
          unregisterTrip = engine.registerSceneView?.(viewId, {
            known: () => own.knownStamps(),
            // The window's undo or redo to its frame (F-75's measurement; a commit's is the release to its frame), from
            // the model as it was when the command was sent.
            sent: (command, sentAt) => {
              if (command !== 'gesture_commit') metricsRef.current?.commandSent(sentAt, own.version);
            },
            deliver: (e) => {
              if ('answer' in e) own.pushAnswer(e.answer);
              else own.markDirty();
            },
          });
        }
        if (metrics) {
          model.onLoaded = (key, bytes, ms) => {
            metrics.load(key, bytes, ms);
            metrics.keyStage('loaded', performance.now());
          };
          model.onScene = (ms, parseMs) => {
            metrics.scene(ms, parseMs);
            metrics.keyStage('scene', performance.now());
          };
          model.onTrip = (trip) => {
            metrics.trip(trip);
          };
        }
        model.setBucket(bucketOf(scaleOf(d2v)));
        refreshDisplayPrefs();
        refreshOverlayBuffering();
        // `display.fastPencilRendering` applies at the next start (01 §7.2 "restart"): read once, before any load.
        const m = model;
        void engine
          .run('prefs.get', { keys: ['display.fastPencilRendering'] })
          .done.then((env) => {
            const v = (env.result as { values?: Record<string, unknown> } | undefined)?.values?.[
              'display.fastPencilRendering'
            ];
            if (v === true) m.fastPencil = true;
          })
          .catch(() => undefined);
      })
      .catch((e: unknown) => {
        el.setAttribute(
          'data-tt-value',
          JSON.stringify({ error: e instanceof Error ? e.message : String(e) }),
        );
      });
    refreshMapping();

    const ro =
      typeof ResizeObserver === 'undefined'
        ? null
        : new ResizeObserver((entries) => {
            const r = entries[0]?.contentRect;
            if (!r || r.width < 1 || r.height < 1) return;
            size = { width: r.width, height: r.height };
            dpr = window.devicePixelRatio || 1;
            canvas.width = Math.max(1, Math.round(r.width * dpr));
            canvas.height = Math.max(1, Math.round(r.height * dpr));
            viewVersion++;
            reportPresence(true);
            void engine
              .report({ viewSizes: { [viewId]: { width: r.width, height: r.height } } })
              .then(refreshMapping, () => undefined);
          });
    ro?.observe(el);
    // This canvas among its view's mounted canvases (presence above); it reports once it has a size.
    const reportMounted = () => {
      if (size.width >= 1 && size.height >= 1) reportPresence(true);
    };
    const mounted = LIVE_CANVASES.get(viewId) ?? new Set<() => void>();
    mounted.add(reportMounted);
    LIVE_CANVASES.set(viewId, mounted);

    let unlisten: (() => void) | null = null;
    void engine
      .onEvent((event) => {
        if (typeof event.generation === 'number') {
          adoptGeneration(event.generation);
        }
        if (
          event.name === 'tool.active.changed' ||
          event.name === 'tool.pen.changed' ||
          event.name === 'tool.options.changed'
        )
          refreshTool();
        // The arrangement changed (a workspace switch, a panel moved): the canvas may have moved without being resized,
        // which the resize observer does not see; its presence is reported again once laid out (CI run 44442647850:
        // "no window shows `drawingView`" after the Drawing workspace was selected, the view on screen).
        if (event.name === 'shell.playbackFrame')
          timelinePlays = (event.payload as { playing?: unknown } | null)?.playing === true;
        // Another scene or project: its effects are not the picture's. The new project's revisions start anywhere.
        const project = event.name === 'project.opened' || event.name === 'project.closed';
        if (project) {
          model?.projectChanged();
          // A mapping asked for in the project before is dropped with it.
          refreshMapping();
        }
        if (project || (event.name === 'app.state.changed' && changedScene(event.payload))) effects.forget();
        if (event.name === 'workspace.changed') {
          requestAnimationFrame(() => {
            if (!stopped && size.width >= 1 && size.height >= 1) reportPresence(true);
          });
        }
        // SI-148: the family chosen last runs in the Camera view.
        if (event.name === 'tool.active.changed') sceneFamily = false;
        if (event.name === 'anim.tool.changed') {
          sceneFamily = true;
          refreshSceneTool();
        }
        if (event.name === 'fx.renderer.options.changed' || event.name === 'project.opened')
          refreshOverlayBuffering();
        if (event.name === 'prefs.changed') {
          const keys = (event.payload as { keys?: unknown } | null)?.keys;
          if (Array.isArray(keys) && keys.some((k) => DISPLAY_PREFS.includes(String(k))))
            refreshDisplayPrefs();
        }
        if (event.name === 'edit.selection.changed') {
          const p = event.payload as Record<string, unknown> | null;
          if (p?.['context'] === 'staging' && Array.isArray(p['ids']))
            selectedIds = new Set(p['ids'].filter((x): x is string => typeof x === 'string'));
        }
        // A text session the kernel ended because its target can no longer be edited here (an agent locked or hid it):
        // the person is told why, as for every refusal (ruling D-87).
        if (event.name === 'shell.textEdit') {
          const ended = (event.payload as Record<string, unknown> | null)?.['ended'];
          if (typeof ended === 'object' && ended !== null)
            messagesRef.current?.refused(ended, 'draw.text.set');
        }
        // The system font list was read (ruling E-43): the text boxes and bounds the state reads left out until then.
        if (
          event.name === 'shell.fontsLoading' &&
          (event.payload as Record<string, unknown> | null)?.['waiting'] === false
        ) {
          model?.markDirty();
        }
        if (event.name === 'colour.current.changed') {
          const c = (event.payload as Record<string, unknown> | null)?.['colourId'];
          // `colourId` is null when the current palette has no colour left (M7 design note 1, the index rule).
          currentColour = typeof c === 'string' ? c : null;
          refreshStyle();
        }
        if (event.name === 'shell.view') {
          const p = event.payload as Record<string, unknown> | null;
          refreshActiveView();
          if (p?.['viewId'] !== viewId) return;
          if (p['type'] === 'drawing') {
            const m = asAffine(p['drawingToView']);
            if (m) {
              d2v = m;
              viewVersion++;
              model?.setBucket(bucketOf(scaleOf(m)));
              refreshStyle();
            }
            // A Camera view switched back to the Drawing type: its composition changes too.
            if (model?.scene?.viewType === 'camera') model.markDirty();
            return;
          }
          // A Camera view's transform is part of its answer (`cameraToView`) and of its drawing mapping (C43A-R1-01).
          model?.markDirty();
          refreshMapping();
          return;
        }
        metricsRef.current?.keyStage('event', performance.now());
        // A document change (an undo, an agent's change, a commit) to the frame that draws it (F-40's 150 ms).
        if (event.name === 'doc.changed') {
          // F-75: a change whose scene the window's own commit trip already brought is applied: no second trip, and no
          // change-to-frame sample (its frame came before its notice).
          const r = (event.payload as Record<string, unknown> | null)?.['documentRev'];
          const rev =
            typeof r === 'bigint' ? r : typeof r === 'number' && Number.isSafeInteger(r) ? BigInt(r) : null;
          if (rev !== null && model?.covers(rev)) return;
          metricsRef.current?.changed(performance.now(), model?.version ?? 0);
        }
        model?.markDirty();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        unlisten = u;
        // Read again once subscribed (D-86 item 2): nothing between the first read and the subscription is lost.
        refreshTool();
        refreshSceneTool();
        refreshActiveView();
        refreshSelectedIds();
        refreshDisplayPrefs();
        refreshOverlayBuffering();
        refreshMapping();
        model?.markDirty();
      });

    const tick = (frameAt: number) => {
      if (stopped) return;
      raf = requestAnimationFrame(tick);
      if (!model || !renderer) return;
      const began = performance.now();
      model.pixelRatio = dpr;
      model.frame();
      modelVersion.current = model.version;
      const scene = model.scene;
      const m = model;
      const nextNotice = skinNotice(scene, (e) => m.skinLoadFailed(e));
      if (nextNotice !== noticeRef.current) {
        noticeRef.current = nextNotice;
        setNotice(nextNotice);
      }
      playAgent();
      // The committed state is drawn (or the commit was refused): the overlay and preview give way to it (preview
      // note §4).
      life.frame(
        { settledVersion: model.settledVersion, settledDocumentRev: model.settledDocumentRev },
        performance.now(),
      );
      if (scene && (scene.colours !== lastColours || colourPreviews.version !== lastPreviews)) {
        const applying = colourPreviews.applying();
        if (colourPreviews.version !== lastPreviews) {
          renderer.setGradientStops(gradientPreviews(applying));
          model.particles?.hold(applying);
          previewRedraw = true;
        }
        renderer.setColours(withSolidPreviews(scene.colours, applying));
        coloursDrawn += 1;
        lastColours = scene.colours;
        lastPreviews = colourPreviews.version;
      }
      const camera = scene?.viewType === 'camera' ? scene : null;
      // D-53: the gesture's preview and overlay, as drawn in this view now (none under another view type or mapping).
      const here = drawnInView(owner, viewNow());
      const pv = here ? preview : null;
      const ov = here ? combine(combine(overlay, motionOverlay), recordOverlay) : null;
      // The Camera view's drawing mapping depends on the composition (the current element, the frame, the camera):
      // asked again at each scene answer (C43A-R1-01), also one with the same picture: between two elements of which
      // neither has anything drawn the picture stays and the mapping does not (C72B-R2L-01).
      if (camera && model.answers !== mappedAnswer) {
        mappedAnswer = model.answers;
        refreshMapping();
      }
      const key = `${String(model.selectionVersion)}/${String(viewVersion)}/${String(model.version)}/${actingTool()}`;
      if (key !== selectionKey) {
        selectionKey = key;
        // Only a Top or Side build asked below may still apply its result (F-40 step 2).
        orthoAsked = '';
        const ortho = scene?.viewType === 'top' || scene?.viewType === 'side' ? scene : null;
        if (camera) {
          // A bone drag's preview: its bones, furniture and selection boxes in place of the answer's (design note 13
          // §11, §12); the answer itself otherwise.
          const previewed = withBonePreview(here ? withShadow(camera) : camera, bonePreview);
          const c = cameraOverlay(previewed, size.width, size.height, sceneFamily ? sceneTool : null);
          // M6 C6.1 (design note 4 §3.2): the staging overlays over M4's; the furniture of Rotate, Skew and Scale from
          // the answer (Select and Transform keep M4's, the same handles).
          // A drag's preview moves the selection's overlay and the furniture; the paths and markers stay (M6 C6.1b).
          const st = stagingTris(
            previewed,
            sceneFamily && !['select', 'transform'].includes(sceneTool),
            true,
          );
          const moving = combine(c.selection, st.moving);
          const still = combine(c.frame, st.tris);
          selection = {
            tris: combine(still, moving),
            shown: { objects: 0, handles: c.handles.length + st.shown.handles, points: 0, pivot: false },
            handles: c.handles,
          };
          overlayParts = { frame: still, selection: moving };
          anchoredStill = null;
          cameraShown = c.shown;
        } else if (ortho) {
          // The Top and Side views (design note 1 §7): the elements edge-on, the cameras and the overlays.
          // A move's preview drags the selected elements edge-on and the box alone (design note 4 §3.2; M6 C6.1b).
          cameraShown = null;
          const asked = key;
          orthoAsked = asked;
          orthoBuilder.build(ortho, true, (b: OrthoBuilt) => {
            // A later answer, or another view type, has replaced this one: its build is not drawn.
            if (orthoAsked !== asked) return;
            selection = {
              tris: b.moving,
              shown: { objects: 0, handles: b.shown.handles, points: 0, pivot: false },
              handles: [],
            };
            overlayParts = { frame: null, selection: b.moving };
            anchoredStill = { tris: b.still, planeToView: b.planeToView };
          });
        } else {
          selection = selectionOverlay(
            scene?.selection ?? null,
            scene?.drawingPivot ?? null,
            style.tool,
            d2v,
          );
          overlayParts = { frame: null, selection: selection.tris };
          anchoredStill = null;
          cameraShown = null;
        }
        toolShown = null;
        const tb = scene?.toolBox ?? null;
        if (boxTool() && tb?.tool === boxTool()) {
          const map = here ? toolMap : null;
          const handles = toolBoxOverlay(tb.box, d2v, tb.locked, map);
          toolShown = { tool: tb.tool, locked: tb.locked, handles: 8 };
          selection = { ...selection, tris: combine(selection.tris, handles) };
          overlayParts = { frame: overlayParts.frame, selection: selection.tris };
        }
        // The Edit Texture tool's manipulator (design note 3 §6), from the kernel's matrix; during a drag, the matrix
        // the release's dry run answered.
        const fm = editTextureActive() ? (scene?.fillMapping ?? null) : null;
        fillShown = fm ? fillHandles(fm.kind, fm.matrix).map((p) => apply(d2v, p[0], p[1])) : null;
        if (fm) {
          const handles = fillOverlay(fm, d2v, here ? fillHeld : null);
          selection = { ...selection, tris: combine(selection.tris, handles) };
          overlayParts = { frame: overlayParts.frame, selection: selection.tris };
        }
        // The Text tool (design note 5 §4): the highlight, caret, frame and handles of the session over the selection.
        if (style.tool === 'text' && !(camera && sceneFamily)) {
          selection = {
            ...selection,
            tris: combine(selection.tris, textOverlay(scene?.textEdit ?? null, d2v)),
          };
          if (!camera) overlayParts = { frame: null, selection: selection.tris };
        }
        {
          const te = style.tool === 'text' ? (scene?.textEdit ?? null) : null;
          const entry = scene?.entries.find((x) => x.role === 'current' && !x.outline);
          const next =
            te && entry
              ? {
                  session: {
                    drawingId: entry.drawingId,
                    textId: te.textId,
                    anchor: te.anchor,
                    caret: te.caretIndex,
                    ...editorPlace(te, d2v),
                  },
                  focused: te.viewId === viewId,
                }
              : null;
          const k = JSON.stringify(next);
          if (k !== editorKey.current) {
            editorKey.current = k;
            setEditorRef.current(next);
          }
        }
        contourShown = null;
        if (contourActive() && scene?.contours) {
          const c = contourOverlay(scene.contours, d2v);
          contourShown = c.shown;
          if (camera) selection = { ...selection, tris: combine(selection.tris, c.tris) };
          else {
            selection = { tris: c.tris, shown: { ...selection.shown, objects: 0 }, handles: [] };
            overlayParts = { frame: null, selection: selection.tris };
            anchoredStill = null;
          }
        }
      }
      // The Edit Texture tool's held mapping (M7 design note 3 §6.1): its object's fill follows the handles, from the
      // revision the drag started on, until the preview ends.
      const heldNow = here ? fillHeld : null;
      if (heldNow !== fillHeldShown) {
        fillHeldShown = heldNow;
        const from = scene?.fillMapping ?? null;
        const entry = from ? scene?.entries.find((x) => x.drawingId === from.drawingId) : undefined;
        renderer.setHeldFill(
          heldNow && from && entry
            ? {
                drawingId: from.drawingId,
                rev: entry.rev,
                tag: objectTag(from.objectId),
                from: from.matrix,
                to: heldNow,
              }
            : null,
        );
        previewRedraw = true;
      }
      // What is drawn of the scene's effects, and the picture asked for when the view cannot draw them (M7 design note 5
      // §7.4). The canvas keeps its frame while the device makes room.
      const grabbed = previewKind === 'grab' && pv ? pv : null;
      const toView = camera?.camera?.cameraToView ?? null;
      const shownToView = grabbed && toView ? compose(grabbed, toView) : toView;
      let effectsTick: FallbackTick | null = null;
      if (heldBehind && !heldWaits && !model.asking) heldBehind = false;
      if (camera) {
        // One bound for the scopes' images and the pictures of the particles (M7 design note 7 §4.2).
        const most = launch.effectBytes ?? MAX_SCOPE_BYTES;
        const store = model.particles;
        const pictures = store?.shownBytes() ?? 0;
        const over = store?.over(camera) ?? (pictures > most ? 'sprites' : null);
        const scoped = renderer.scopesFit(
          camera.draws ?? null,
          toView,
          size.width,
          size.height,
          Math.max(0, most - pictures),
        );
        if (scoped === 'pending') return;
        // The room the scopes leave, as soon as the view shows particles: what is asked for is within it (ruling G-67
        // item 2).
        if (store && (store.keeps || store.shows)) store.trim(most - renderer.scopeBytes());
        const verdict = over ? 'refused' : scoped === 'none' && store?.shows ? 'fits' : scoped;
        const px = `${String(canvas.width)}x${String(canvas.height)}`;
        const toDevice = toDevicePixels(toView, canvas.width / size.width, canvas.height / size.height);
        effectsTick = {
          key: verdict === 'none' ? '' : `${pictureKey(camera)}|${toDevice.join(',')}|${px}`,
          size: px,
          verdict,
          particles: over,
          limit: camera.drawsLimit ?? null,
          software: renderer.software,
          busy: timelinePlays
            ? 'play'
            : playing !== null || collector.pressed || pv !== null || colourPreviews.applying().size > 0
              ? 'drag'
              : null,
          behind: heldBehind,
          toDevice,
          now: began,
        };
      }
      const nowShown = effectsTick ? effects.frame(effectsTick) : null;
      if (nowShown?.mode !== effectsShown?.mode || nowShown?.picture !== effectsShown?.picture) {
        renderer.setEffectPicture(nowShown?.picture ?? null);
        previewRedraw = true;
      }
      if ((nowShown?.label ?? null) !== (effectsShown?.label ?? null))
        setEffectsLabel(nowShown?.label ?? null);
      effectsShown = nowShown;
      // What is missing of the particles, where this view draws them itself: the final renderer's picture has them whole.
      const missing = camera && (nowShown?.mode ?? 'tree') === 'tree' ? model.particles?.notice() : null;
      if ((missing ?? null) !== particlesNoticeRef.current) {
        particlesNoticeRef.current = missing ?? null;
        setParticlesNotice(missing ?? null);
      }
      const ink =
        here &&
        overlay &&
        inkHeld?.of === overlay &&
        (nowShown?.mode ?? 'tree') === 'tree' &&
        stands(scene).under
          ? overlay
          : null;
      if (ink !== inkDrawn) previewRedraw = true;
      inkDrawn = ink;
      /** The gesture's feedback on layer 9. */
      const ovOver = ink ? combine(combine(inkHeld?.way ?? null, motionOverlay), recordOverlay) : ov;
      const staticDirty = model.version !== drawnVersion || viewVersion !== drawnView || previewRedraw;
      previewRedraw = false;
      const timed =
        staticDirty && effectsTick !== null && effects.timed(effectsTick) ? performance.now() : null;
      if (staticDirty || collector.active || playing) lastActivity = performance.now();
      if (staticDirty) {
        grid = null;
        if (scene?.grid.visible) {
          // The Camera view's field guide lies on the camera frame (SI-153).
          const g0 = camera ? cameraGridMatrix(camera, scene.grid) : d2v;
          // The Grabber's preview pans everything drawn, the grid included (preview note §3).
          const g = g0 && previewKind === 'grab' && pv ? compose(pv, g0) : g0;
          if (g) {
            grid = new ViewTris();
            gridGeometry(scene.grid, g, size.width, size.height, grid);
          }
        }
        drawnVersion = model.version;
        drawnView = viewVersion;
      }
      // The preview (preview note §3): the Grabber pans both mappings; a scene-tool drag moves the selected
      // occurrences; the selection's overlay moves with a scene or Select drag.
      const grab = grabbed;
      let overlayNow = selection.tris;
      // A scene view (the Camera view with a scene tool, Top, Side) draws its overlay as two parts (ruling F-40 step
      // 3; design note 4 §8.3): the still part, and the moving part through the drag's preview, by the GPU (a drag's
      // frame joins and uploads nothing), each smoothed by the answer's own display option (F-45 item 4).
      const vt = scene?.viewType;
      const sceneParts = (vt === 'camera' && sceneFamily) || vt === 'top' || vt === 'side';
      const followsPreview =
        pv !== null && !previewElements && (previewKind === 'scene' || previewKind === 'drawing');
      const frameParts = sceneParts
        ? sceneFrameParts(
            overlayParts.frame,
            overlayParts.selection,
            scene?.staging?.display ?? null,
            // A pan's preview moves the moving part with the rest (C61C-R1-01).
            followsPreview ? pv : grab,
          )
        : null;
      if (frameParts) {
        overlayNow = frameParts.overlay;
      } else if (followsPreview && overlayParts.selection) {
        overlayNow = combine(overlayParts.frame, mapTris(overlayParts.selection, pv));
      }
      renderer.frame({
        scene: scene && here ? withShadow(scene) : scene,
        drawingToView: grab ? compose(grab, d2v) : d2v,
        cameraToView: shownToView,
        preview:
          previewKind === 'scene' && pv
            ? {
                transform: pv,
                elements: previewElements ?? selectedIds,
                carried: previewElements && !previewNode ? null : carriedIn(scene ?? null, previewNode),
              }
            : null,
        split:
          previewKind === 'drawing' && pv && parts?.ready === 2
            ? { drawingId: parts.drawingId, rest: parts.rest, selection: parts.selection, transform: pv }
            : previewKind === 'envelope' && here && toolMap && parts?.ready === 2
              ? {
                  drawingId: parts.drawingId,
                  rest: parts.rest,
                  selection: parts.selection,
                  transform: IDENTITY,
                  map: toolMap,
                }
              : null,
        moved:
          previewKind === 'reposition' && here && toolMap && toolPress && !toolPress.locked
            ? (() => {
                const e = scene?.entries.find((x) => x.role === 'current' && !x.outline);
                return e ? { drawingId: e.drawingId, map: toolMap } : null;
              })()
            : null,
        width: size.width,
        height: size.height,
        dpr,
        staticDirty: staticDirty || !overlayBuffering,
        ...(nowShown?.mode === 'plain'
          ? { effects: { mode: 'plain' as const } }
          : nowShown?.mode === 'picture' && nowShown.pictureToDevice
            ? { effects: { mode: 'picture' as const, made: nowShown.pictureToDevice } }
            : {}),
        grid,
        // The selection under the gesture in progress (the drag's own feedback on top). A scene view keeps the
        // feedback apart: joined with the overlay it would rebuild and re-upload the whole overlay at every drag frame.
        overlay: frameParts ? overlayNow : combine(overlayNow, ovOver),
        held: ink,
        ...(frameParts
          ? {
              gesture: ovOver,
              moving: frameParts.moving,
              // A pan's preview moves the anchored part through its mapping (C61C-R1-01).
              anchored:
                (vt === 'top' || vt === 'side') && anchoredStill
                  ? grab
                    ? { tris: anchoredStill.tris, planeToView: compose(grab, anchoredStill.planeToView) }
                    : anchoredStill
                  : null,
              ...(frameParts.overlaySmooth === undefined ? {} : { overlaySmooth: frameParts.overlaySmooth }),
            }
          : {}),
      });
      if (timed !== null && effectsTick) {
        const { size: at, software } = effectsTick;
        void renderer.finish().then(
          () => {
            effects.redrawn(performance.now() - timed, at, software);
          },
          () => undefined,
        );
      }
      if (metrics) {
        const now = performance.now();
        // The frame time is the interval between frames (the rAF timestamps); the work is this callback's.
        metrics.frame(frameAt, now - began, collector.active || playing !== null);
        // Input-to-ink, and for a previewed drag its feedback: the frame that draws the samples so far (plan §6).
        // A Perspective or Reposition All drag's feedback is its map (design note 4 §10), drawn with the overlay.
        if (ov || pv || (here && toolMap)) metrics.inkDrawn(now);
        // Committed when the window shows the committed state: every drawing resident at its scene revision.
        metrics.drawn(model.settledVersion, now);
      }
      const publish = metrics !== null && began - metricsAt >= 500;
      if (publish) metricsAt = began;
      const stats = renderer.stats();
      const particlesWhole = scene && model.particles?.shows ? model.particles.settled(scene) : null;
      const shadowDrawn = (scene && here ? withShadow(scene) : scene)?.staging?.shadow ?? null;
      const inputs = JSON.stringify([
        renderer.kind,
        engine.generation(),
        model.residentVersion,
        model.failures.length,
        model.failures[model.failures.length - 1] ?? null,
        lastGesture,
        selection.shown,
        scene?.viewType ?? null,
        scene?.staging?.furniture?.tool ?? null,
        scene?.staging?.furniture?.box ?? null,
        scene?.staging?.furniture?.handles.find((h) => h.kind === 'rotate')?.at ?? null,
        scene?.staging?.furniture?.handles ?? null,
        scene?.staging?.bones ?? null,
        shadowDrawn,
        scene?.camera ?? null,
        scene?.cameras ?? null,
        previewKind,
        pv,
        ov !== null,
        cameraShown,
        toolShown,
        toolMap,
        coloursDrawn,
        effectsShown?.mode ?? null,
        effectsShown?.label ?? null,
        effectsShown ? drawnVersion : null,
        particlesWhole,
        particlesWhole === null ? null : (scene?.frame ?? null),
        fillShown,
        contourShown,
        contourDrawn,
        stats.drawn,
        stats.residentDrawings,
        stats.residentBytes,
        stats.lastError,
        fallback ?? null,
        lastRecord.length,
      ]);
      if (!publish && inputs === summaryKey) return;
      summaryKey = inputs;
      // Written losslessly: revisions are exact 64-bit integers (`bigint`).
      let next = stringifyWireJson({
        backend: renderer.kind,
        generation: engine.generation(),
        drawings: [...model.resident.entries()].map(([id, r]) => ({ id, rev: r.rev, bucket: r.bucket })),
        failures: model.failures.slice(-3),
        gesture: lastGesture,
        selection: selection.shown,
        viewType: scene?.viewType ?? null,
        // The preview's affine and corners of the selection box under it, for the e2e (PV2).
        ...(pv ? { preview: { kind: previewKind, transform: pv } } : {}),
        // Whether a gesture's overlay is drawn in this view (a drawing tool's stroke until its commit is drawn; rulings
        // D-50, D-53: not under another view type or mapping).
        overlay: ov !== null,
        ...(cameraShown ? { camera: cameraShown } : {}),
        // What the view shows of the scene's effects (M7 design note 5 §7.4), and the model's version it was drawn at: a
        // held value's frame, for the measurements (§7.6).
        ...(effectsShown
          ? { effects: { shows: effectsShown.mode, label: effectsShown.label, drawn: drawnVersion } }
          : {}),
        // Whether the particles shown are the frame's own, in their finest pictures (M7 C7.3b): what a capture waits for, and
        // of which frame the scene is, for the measurements (design note 7 §10).
        ...(particlesWhole === null
          ? {}
          : { particles: { frame: scene?.frame ?? null, settled: particlesWhole } }),
        // The scene tool's furniture box in view pixels (M6 C6.1b): where a press grabs the selection, for the e2e and
        // the measurements (the window's own picture of the answer; the kernel classifies the press).
        // With the Record tool, its rotation handle as drawn (form 1.8; F-102 item 2).
        ...(scene?.staging?.furniture
          ? {
              furniture: {
                tool: scene.staging.furniture.tool,
                box: scene.staging.furniture.box,
                ...rotateHandleOf(scene.staging.furniture),
              },
            }
          : {}),
        // A Drop Shadow's handles as drawn, in view pixels, a held drag's included (M7 C7.2b, design note 5 §6): where the
        // pixel and three-way rows press one.
        ...(shadowDrawn
          ? {
              shadow: {
                effectId: shadowDrawn.effectId,
                matrix: shadowDrawn.matrix,
                handles: shadowDrawn.handles,
              },
            }
          : {}),
        // The drawn motion points in view pixels (M6 C6.2b): where the measurements press a point (design note 10 §8).
        ...(scene?.staging?.paths.length
          ? {
              motionPoints: scene.staging.paths.flatMap((path) =>
                path.motionPoints.map((q) => ({
                  nodeId: path.nodeId,
                  id: q.id,
                  kind: q.kind,
                  frame: q.frame,
                  at: apply(overlayToView(scene), q.at[0], q.at[1]),
                })),
              ),
            }
          : {}),
        // The Camera view's camera output frame in view pixels (its corners (0, 0) and (w, h) mapped): where the
        // three-way raster row compares the view's pixels with the kernel's render (F-92; M6 C6.3b, design note 13 §8).
        ...(scene?.camera
          ? {
              cameraFrame: [
                apply(scene.camera.cameraToView, 0, 0),
                apply(scene.camera.cameraToView, scene.camera.size[0], scene.camera.size[1]),
              ],
            }
          : {}),
        // The bone overlay's bones in view pixels, and the bone tools' handles (form 1.9; M6 C6.3b, design note 13 §8):
        // where the rows press a bone, its tip or a zone handle.
        ...(scene?.staging?.bones?.length
          ? {
              bones: scene.staging.bones.flatMap((k) =>
                k.bones.map((b) => ({
                  skeletonId: k.skeletonId,
                  boneId: b.boneId,
                  root: apply(overlayToView(scene), b.root[0], b.root[1]),
                  tip: apply(overlayToView(scene), b.tip[0], b.tip[1]),
                  selected: b.selected,
                })),
              ),
            }
          : {}),
        ...(scene?.staging?.furniture?.handles.some((h) => BONE_HANDLES.has(h.kind))
          ? {
              boneHandles: scene.staging.furniture.handles
                .filter((h) => BONE_HANDLES.has(h.kind))
                .map((h) => ({ kind: h.kind, index: h.index, at: h.at })),
            }
          : {}),
        // A Top or Side view's cameras and their field-of-view handles in view pixels (M6 C6.1b round 1): where the
        // OS-form row presses a wedge handle (ruling F-46 item 2).
        ...(scene?.cameras?.length
          ? { cameras: scene.cameras.map((c) => ({ elementId: c.elementId, handles: c.handles })) }
          : {}),
        // The Contour Editor's overlay and, during a drag, its preview's changed anchors in view pixels (PV2).
        ...(contourShown ? { contours: contourShown } : {}),
        // Perspective and Reposition All: the box's handles, and during a drag the preview's map (drawing units).
        ...(toolShown ? { toolBox: toolShown } : {}),
        coloursDrawn,
        ...(fillShown ? { fillHandles: fillShown } : {}),
        ...(toolMap && here ? { toolPreview: toolMap } : {}),
        ...(contourDrawn && here ? { contourPreview: contourDrawn } : {}),
        ...(({ drawn, residentDrawings, residentBytes, lastError }) => ({
          drawn,
          residentDrawings,
          residentBytes,
          lastError,
        }))(stats),
        ...(fallback ? { fallback } : {}),
        ...(metrics && publish ? { metrics: metrics.snapshot() } : {}),
      });
      // Between metric publications the summary keeps its last metrics, so it changes only when something did.
      if (metrics && !publish) return;
      if (lastRecord) next = `${next.slice(0, -1)},"lastGesture":${lastRecord}}`;
      if (next !== summary) {
        summary = next;
        el.setAttribute('data-tt-value', next);
      }
    };
    raf = requestAnimationFrame(tick);

    // The input path (design note 2 §2): pointer events in view pixels (the canvas fills its view window).
    const sample = (e: PointerEvent | WheelEvent): DomSample => {
      const r = canvas.getBoundingClientRect();
      const pe = e as Partial<PointerEvent>;
      return {
        x: e.clientX - r.left,
        y: e.clientY - r.top,
        pressure: pe.pressure ?? 1,
        tiltX: pe.tiltX ?? 0,
        tiltY: pe.tiltY ?? 0,
        pointerType: pe.pointerType ?? 'mouse',
        button: e.button,
        buttons: e.buttons,
        shiftKey: e.shiftKey,
        altKey: e.altKey,
        ctrlKey: e.ctrlKey,
        metaKey: e.metaKey,
        timeStamp: e.timeStamp,
      };
    };
    /** When a commit's answer lets the overlay and preview go (C43B-R2S-02, C43B-R3S-02; preview note §4): after a step,
     *  a scene resident at the revision the commit answered with; without one, a short deadline. */
    const clearAt = (env: CommitAnswer): ClearAt => {
      const step = answerMadeStep(env);
      return {
        documentRev: step ? answerRevision(env) : null,
        deadline: step ? null : performance.now() + (env.status === 'error' ? 0 : 400),
        afterVersion: model?.version ?? 0,
      };
    };
    const commit = (req: ReturnType<GestureCollector['up']>) => {
      if (!req) return;
      // The temporary pan (Space held at the press): the view pans by the drag, `view.pan.set` (view state, no step);
      // the active tool did not act.
      if (press?.pan) {
        const first = req.events[0];
        const last = req.events[req.events.length - 1];
        const token = gestureToken;
        if (first && last && (first.x !== last.x || first.y !== last.y)) {
          const panned = engine
            .run('view.pan.set', { viewId, by: { x: last.x - first.x, y: last.y - first.y } })
            .done.then((env) => {
              lastGesture =
                env.status === 'error'
                  ? { status: 'error', code: env.error?.code ?? 'error' }
                  : { status: env.status };
              lastRecord = stringifyWireJson({
                origin: 'user',
                tool: 'temporaryPan',
                status: env.status,
                commands: [
                  {
                    commandId: 'view.pan.set',
                    params: { viewId, by: { x: last.x - first.x, y: last.y - first.y } },
                  },
                ],
              });
              if (env.status === 'error') messagesRef.current?.refused(env.error, 'view.pan.set');
              if (token !== null) life.answered(token, clearAt(env));
            });
          // The modal state ends once the pan has answered (as a commit's, SI-157).
          order.endAfter(panned);
        } else order.endAfter(Promise.resolve());
        return;
      }
      // The record names the tool that acted (a scene tool in the scene family), as the modal state does.
      const tool = actingTool();
      const mapping = d2v;
      const token = gestureToken;
      // A scene view's release names the grab its press recorded (design note 2 §7).
      const grab = scenePress;
      scenePress = null;
      const recorded = recordFrame;
      recordFrame = null;
      // No dots answer after the release moves the frame (the drawn dots stay until the commit is drawn).
      recordAsk?.stop();
      recordAsk = null;
      // Nor a bone preview answer: the drawn preview stays until the committed answer is drawn.
      boneAsk?.stop();
      boneAsk = null;
      // The Edit Texture tool's last ask is the release's own point: the held manipulator is the released one until the
      // committed answer is drawn (D-53).
      const released = req.events[req.events.length - 1];
      if (previewKind === 'fill' && grab && released) {
        fillAsk ??= fillAsker(grab);
        fillAsk.ask({
          x: released.x,
          y: released.y,
          samples: req.events.map((q): [number, number] => [q.x, q.y]),
        });
      }
      const atLeast = shadowHeld?.stopped ?? false;
      const request = grab ? grab.then((grabId) => (grabId === null ? req : { ...req, grabId })) : req;
      void order.commitThenEnd(request).then((env) => {
        // A recording's release: committed, the kernel made the current frame F0 + N (design note 7 §2 step 6); refused,
        // the frame the press had comes back (F-102 item 3).
        if (env.status === 'error' && recorded) {
          recordFrame = recorded;
          recordFrameBack();
        }
        lastRecord = stringifyWireJson(gestureRecord('user', tool, mapping, req, env));
        metrics?.answered(performance.now());
        lastGesture =
          env.status === 'error'
            ? { status: 'error', code: env.error?.code ?? 'error' }
            : { status: env.status };
        // A refused gesture: the status line, as every input's refusal (rulings D-81, D-87; `refusals.ts`).
        if (env.status === 'error') messagesRef.current?.refused(env.error, `tool:${tool}`);
        // The person's click selected a motion point: its page comes forward (F-101 item 2).
        else if (selectedMotionPoint(env.result)) showPropertiesPage('motionPoint', engine);
        // The person's click selected a node in the view: it is current in the Timeline, its page comes forward (05
        // line 396, F-138 item 2).
        else if (madeNodeCurrent(env.result)) showPropertiesPage('element', engine);
        else if (atLeast)
          messagesRef.current?.status(
            'The shadow stops here: drawn as a line it would have no handles to bring it back with.',
          );
        // The overlay stays until the committed drawing is drawn (C43B-R2S-02: no deadline after a step), briefly when
        // nothing changed, and not at all after a refusal; an answer for a gesture that is no longer current (a later
        // press, another generation, a closed window) clears nothing.
        const armed = token !== null && life.answered(token, clearAt(env));
        if (armed && env.status === 'error') overlay = null;
      });
    };
    // An agent gesture is shown over at most about two seconds of frames, at least 16 events a frame (its simulated
    // time is not waited for: P3).
    const AGENT_EVENTS_PER_FRAME = 16;
    const AGENT_PLAYBACK_FRAMES = 120;
    const playAgent = () => {
      if (!playing) {
        if (collector.active) return;
        const next = agentQueue.shift();
        if (!next) return;
        // The agent's gesture is a gesture of its own from its first frame: an earlier commit's answer does not clear
        // its overlay, and a user press makes its own answer obsolete.
        playing = { input: next, shown: 0, points: [], token: life.begin() };
        owner = viewNow();
        reportGesture(true);
      }
      const events = Array.isArray(playing.input.request['events'])
        ? (playing.input.request['events'] as Record<string, unknown>[])
        : [];
      const perFrame = Math.max(AGENT_EVENTS_PER_FRAME, Math.ceil(events.length / AGENT_PLAYBACK_FRAMES));
      const end = Math.min(events.length, playing.shown + perFrame);
      for (let i = playing.shown; i < end; i++) {
        const e = events[i];
        if (e && typeof e['x'] === 'number' && typeof e['y'] === 'number')
          playing.points.push([e['x'], e['y']]);
      }
      playing.shown = end;
      const asked = playing.input.request;
      const pressed = events[0]?.['modifiers'];
      gestureDrawn(
        playing.points,
        heldBy(asked['pointerType'], Array.isArray(pressed) ? pressed : []),
        typeof asked['tool'] === 'string' ? asked['tool'] : undefined,
      );
      if (playing.shown < events.length) return;
      const done = playing;
      playing = null;
      metrics?.released(performance.now(), model?.version ?? 0);
      const request = done.input.request as { view: string; events: WireEvent[]; tool?: unknown };
      const mapping = d2v;
      const token = done.token;
      void order.commitThenEnd({ ...request, agentRequest: done.input.requestId }).then((env) => {
        const tool = typeof request.tool === 'string' ? request.tool : style.tool;
        lastRecord = stringifyWireJson(gestureRecord('agent', tool, mapping, request, env));
        metrics?.answered(performance.now());
        lastGesture =
          env.status === 'error'
            ? { status: 'error', code: env.error?.code ?? 'error' }
            : { status: env.status };
        life.answered(token, clearAt(env));
      });
    };
    /** A secondary press while a scene view's gesture is held ends it as Escape does, and opens no menu (06 §3.4 of a
     *  shadow's handles; ruling G-46 item 5): nothing is sent, at the press or at the primary button's release. One rule
     *  for everything a scene tool holds; a stroke of a drawing tool and a pan go on. */
    const cancelledBySecondary = (): boolean => {
      const vt = model?.scene?.viewType ?? windowType.current;
      const scene = (vt === 'camera' && sceneFamily) || vt === 'top' || vt === 'side';
      if (!collector.pressed || navigates || !scene) return false;
      menuSpent = true;
      cancelGesture();
      return true;
    };
    const onDown = (e: PointerEvent) => {
      // V9 (answer 4; SI-142): a press in a view window that is not the active view activates it first (user origin,
      // UI state, no undo step); the same press is then the tool's press.
      if (activeView !== null && activeView !== viewId) {
        activeView = viewId;
        void engine.run('view.active.set', { viewId }).done.catch(() => undefined);
      }
      // The secondary click is the context menu's, never a tool gesture (design note 1 §9): a secondary press, and on
      // macOS a Control-press, is remembered and opens the menu at release unless it was dragged (SI-172).
      menuSpent = false;
      if (e.button === 2 || (mac && e.button === 0 && e.ctrlKey)) {
        if (cancelledBySecondary()) return;
        secondary = { x: e.clientX, y: e.clientY };
        return;
      }
      // A bone tool's press in the Top or Side view does nothing (design note 13 §2; ruling F-130 item 6, C63B-R1S-06):
      // no collector, no scene press, no preview (the cursor shows the tool unavailable). The temporary pan still pans.
      if (pressIgnored(model?.scene?.viewType ?? windowType.current ?? '', sceneTool, spaceHeld)) return;
      if (playing) {
        // P2: the user's press wins; the agent's gesture is discarded before any command.
        void engine.gestureAbort(playing.input.requestId).catch(() => undefined);
        playing = null;
        overlay = null;
      }
      if (!collector.down(sample(e))) return;
      e.preventDefault();
      canvas.setPointerCapture(e.pointerId);
      // A new gesture: an earlier commit still unanswered no longer clears anything (its overlay gives way here).
      gestureToken = life.begin();
      owner = viewNow();
      reportGesture(true);
      // The navigation tools act on the view in every view, the scene views included (02 line 660, 05 §3.1;
      // C61C-R1-01): the Grabber chosen last, or the temporary pan; the Zoom tool chosen last. They draw no stroke.
      const navPan = spaceHeld || (!sceneFamily && style.tool === 'grabber');
      const navZoom = !spaceHeld && !sceneFamily && style.tool === 'zoom';
      navigates = navPan || navZoom;
      pressGrab = null;
      pressTool = null;
      if (navigates) overlay = null;
      else gestureDrawn(collector.points, collector.by);
      // Which preview this drag takes (preview note §3).
      const s = sample(e);
      endPreview();
      press = {
        p: [s.x, s.y],
        constrain: e.shiftKey,
        alternate: e.altKey,
        // SI-172: on macOS Control-click is the context menu, so Command alone is the temporary-select modifier.
        tempSelect: mac ? e.metaKey : e.ctrlKey || e.metaKey,
        pan: spaceHeld,
      };
      const inCamera = model?.scene?.viewType === 'camera';
      // A press of the scene family (a scene tool in the Camera view; the Top and Side views always): the kernel records
      // what it grabs now, so the release acts on it even if the scene changed meanwhile (design note 2 §7).
      const vt = model?.scene?.viewType ?? windowType.current;
      void dropScenePress();
      previewElements = null;
      previewNode = null;
      if (((inCamera && sceneFamily) || vt === 'top' || vt === 'side') && !navPan && !navZoom) {
        const modifiers = [
          ...(e.shiftKey ? ['shift'] : []),
          ...(e.altKey ? ['alt'] : []),
          ...(e.ctrlKey ? ['ctrl'] : []),
          ...(e.metaKey ? ['meta'] : []),
        ];
        pressGrab = null;
        pressTool = null;
        movedTo = null;
        boneFeed.press();
        const pressed: Promise<number | null> = engine
          .sceneGesture({ phase: 'press', view: viewId, x: s.x, y: s.y, modifiers })
          .then((a) => {
            // A refused press says why on the status line (rulings F-46 items 1 and 2, D-87): peg-only mode's ignored
            // pick (`anim.pegOnlyNoPeg`), the camera wedge's handle and its owner (F-3).
            if (!a.ok) {
              messagesRef.current?.refused(a.error, `tool:${actingTool()}`);
              return null;
            }
            const g = a.value['grab'];
            pressGrab = typeof g === 'object' && g !== null ? (g as Record<string, unknown>) : null;
            pressTool = a.value['tool'];
            // F-90: a recording's press held holds back the key bindings until the release or a cancel.
            if (isRecordPress(pressTool, pressGrab) && collector.pressed) setRecordingHeld(true);
            // F-137 item 3 (C63B-R2S-03): a move made before this answer is previewed now, without another move.
            if (scenePress === pressed) boneFeed.answered();
            // A shadow's drag made before this answer, the same.
            if (scenePress === pressed && movedTo) holdShadow(movedTo);
            return typeof a.value['grabId'] === 'number' ? a.value['grabId'] : null;
          })
          .catch(() => null);
        scenePress = pressed;
      }
      // Every scene tool previews its drag, in all three scene views (design note 4 §3.2; M6 C6.1b); a pan previews as the
      // Grabber in every view; the Zoom tool previews nothing (its click steps the zoom at the release).
      if (navPan) previewKind = 'grab';
      else if (navZoom) previewKind = null;
      else if ((inCamera && sceneFamily) || vt === 'top' || vt === 'side') previewKind = 'scene';
      else if (editTextureActive() && engine.fillPress) {
        // The Edit Texture tool (design note 3 §6): the kernel records the manipulated object and the handle under the
        // press (`fill_press`); the release's commit carries the grab id, as a scene press's does.
        const modifiers = [
          ...(e.shiftKey ? ['shift'] : []),
          ...(e.altKey ? ['alt'] : []),
          ...(e.ctrlKey ? ['ctrl'] : []),
          ...(e.metaKey ? ['meta'] : []),
        ];
        scenePress = engine
          .fillPress({ view: viewId, x: s.x, y: s.y, modifiers })
          .then((a) => {
            const g = typeof a === 'object' && a !== null ? (a as Record<string, unknown>)['grabId'] : null;
            return typeof g === 'number' ? g : null;
          })
          .catch(() => null);
        previewKind = 'fill';
      } else if (boxTool()) {
        // Perspective and Reposition All (design note 4 §5): the press is classified on the kernel's box; the release's
        // command is the kernel's. A refused command (grey handles) draws no preview.
        const tool = boxTool() ?? 'perspective';
        const tb = model?.scene?.toolBox ?? null;
        const box = tb?.tool === tool ? tb.box : null;
        toolPress = {
          tool,
          box,
          handle: box ? toolHandleAt(box, d2v, [s.x, s.y], tool === 'repositionAll') : null,
          alternate: e.altKey,
          constrain: e.shiftKey,
          mapping: tb?.mapping ?? 'auto',
          d2v,
          locked: tb?.locked ?? false,
        };
        previewKind = tool === 'perspective' ? 'envelope' : 'reposition';
        if (tool === 'perspective' && toolPress.handle && !toolPress.locked) loadParts(false);
      } else if (contourActive()) {
        // The press classifies its target with the kernel's rule (`contourHitAt`); the release's command is the
        // kernel's. A locked drawing draws no preview (the refusal is the kernel's).
        previewKind = 'contour';
        const c = model?.scene?.contours ?? null;
        contourPress = { target: contourHitAt(c, d2v, [s.x, s.y]), alternate: e.altKey, d2v, dragged: false };
      } else if (!inCamera && style.tool === 'select') {
        previewKind = 'drawing';
        loadParts();
      }
    };
    /** A Drop Shadow's drag at `now` (view pixels): its picture and its handles follow (`shadowDrag`). */
    const holdShadow = (now: [number, number]) => {
      const scene = model?.scene;
      if (previewKind !== 'scene' || !press || !scene || !isShadowGrab(pressGrab)) return;
      const next = heldShadow(scene, pressGrab, press.p, now, press.constrain);
      if (!next) return;
      shadowHeld = next;
      overlay = null;
      viewVersion++;
    };
    /** The preview's affine for the drag from the press to `now` (view pixels), or null. */
    const previewAt = (now: [number, number]): Affine | null => {
      const scene = model?.scene;
      if (!press || !scene) return null;
      if (previewKind === 'grab') return grabberPreview(press.p, now);
      if (previewKind === 'drawing') {
        const b = scene.selection?.bounds ?? null;
        return drawingPreview(b, scene.drawingPivot, d2v, press.p, now, press.constrain);
      }
      if (previewKind !== 'scene') return null;
      // The scene tools' preview (`sceneDragPreview`): a Motion tool's or a bone's drag takes none (their previews are
      // the dry runs', `motionAsk` and `boneAsk`); an arm's or a ghost's drag moves its elements.
      const r = sceneDragPreview(scene, pressGrab, pressTool, sceneTool, press, now);
      previewElements = r.elements;
      previewNode = r.node ?? null;
      return r.affine;
    };
    /** The Motion tool's path preview for the press `pressed` (its grab id): each answer replaces the drawn path; a
     *  refused or malformed answer draws none (the release still commits or refuses on its own). */
    const showMotion = (a: unknown) => {
      const sc = model?.scene;
      let next: ViewTris | null;
      try {
        next = a !== null && sc ? motionPreviewTris(a, overlayToView(sc)) : null;
      } catch {
        next = null;
      }
      motionOverlay = next;
      // The path is the drag's feedback: no marquee beside it.
      if (next) overlay = null;
      viewVersion++;
    };
    const clearMotion = () => {
      if (motionOverlay) viewVersion++;
      motionOverlay = null;
    };
    /** The Edit Texture tool's drag preview for the press `pressed` (its grab id): each answer's matrix replaces the
     *  held one; a refused or malformed answer keeps the last good one (the release reports a refusal). */
    const fillAsker = (pressed: Promise<number | null>) =>
      new LatestAsk<{ x: number; y: number; samples: [number, number][] }, unknown>(
        async ({ x, y, samples }) => {
          const grabId = await pressed;
          if (grabId === null || !engine.fillPreview) return null;
          return engine.fillPreview({ view: viewId, grabId, x, y, samples });
        },
        (a) => {
          if (a === null) return;
          let next: Matrix | null;
          try {
            next = fillPreviewOf(a).matrix;
          } catch {
            return;
          }
          if (!next) return;
          fillHeld = next;
          viewVersion++;
        },
      );
    const motionAsker = (pressed: Promise<number | null>) =>
      new LatestAsk<[number, number], unknown>(
        async ([x, y]) => {
          const grabId = await pressed;
          if (grabId === null || !engine.scenePathPreview) return null;
          return engine.scenePathPreview({ view: viewId, grabId, x, y });
        },
        showMotion,
        clearMotion,
      );
    /** A bone tool's drag preview for the press `pressed` (design note 13 §11): each answer replaces the drawn bones,
     *  furniture and skin; a refused or malformed answer keeps the last good one (the release reports a refusal). */
    const boneAsker = (pressed: Promise<number | null>) =>
      new LatestAsk<BoneAskAt, unknown>(
        async ({ x, y, modifiers, samples }) => {
          const grabId = await pressed;
          if (grabId === null || !engine.sceneBonePreview) return null;
          return engine.sceneBonePreview({ view: viewId, grabId, x, y, modifiers, samples });
        },
        (a) => {
          if (a === null) return;
          let next: BonePreview;
          try {
            next = bonePreviewOf(a);
          } catch {
            return;
          }
          bonePreview = next;
          model?.previewSkins(next);
          viewVersion++;
        },
      );
    // The bone preview's feed (design note 13 §11; F-137 items 3 and 4): the newest move, asked with the stroke's points
    // while the press is a bone grab in the Camera view with the button down: at each move, and when the press answers.
    const boneFeed = new BoneFeed(
      () =>
        collector.pressed &&
        previewKind === 'scene' &&
        model?.scene?.viewType === 'camera' &&
        isBoneGrab(pressGrab) &&
        engine.sceneBonePreview !== undefined &&
        scenePress !== null,
      () => collector.points,
      (at) => {
        if (!scenePress) return;
        boneAsk ??= boneAsker(scenePress);
        boneAsk.ask(at);
      },
    );
    /** The Record tool's dots for the press `pressed`: each answer replaces the drawn dots; a refused or malformed answer
     *  draws none (the release still records or refuses on its own). */
    const recorder = (pressed: Promise<number | null>) =>
      new LatestAsk<RecordSample[], unknown>(
        async (samples) => {
          const grabId = await pressed;
          if (grabId === null || !engine.recordDots) return null;
          return engine.recordDots({ view: viewId, grabId, samples });
        },
        (a) => {
          let next: ViewTris | null;
          let dots: ReturnType<typeof recordDotsOf> = [];
          try {
            dots = a === null ? [] : recordDotsOf(a);
            next = a === null ? null : recordDotsTris(dots);
          } catch {
            next = null;
          }
          if (next || recordOverlay) viewVersion++;
          recordOverlay = next;
          // The current frame advances with the frames captured (F-102 item 3).
          const moved = recordFrameFollow(recordFrame, dots);
          if (moved) {
            recordFrame = moved;
            void engine.run('timeline.currentFrame.set', { frame: moved.at }).done.catch(() => undefined);
          }
        },
        () => {
          if (recordOverlay) viewVersion++;
          recordOverlay = null;
        },
      );
    /** The motion point page's TCB drag (`tt-path-preview`): a scene view previews the path with the slider's value;
     *  `null` (the release, the page closed) drops it. */
    const onPathPreview = (e: Event) => {
      const set = e instanceof CustomEvent ? (e.detail as Record<string, unknown> | null) : null;
      const vt = model?.scene?.viewType;
      if (!set || !engine.scenePathPreview || !(vt === 'top' || vt === 'side' || vt === 'camera')) {
        pageAsk?.stop();
        pageAsk = null;
        if (!motionAsk) clearMotion();
        return;
      }
      pageAsk ??= new LatestAsk<Record<string, unknown>, unknown>(
        (members) => engine.scenePathPreview?.({ view: viewId, set: members }) ?? Promise.resolve(null),
        showMotion,
        clearMotion,
      );
      pageAsk.ask(set);
    };
    const onMove = (e: PointerEvent) => {
      reportPointer(e, false);
      // A second button pressed while the first is down is told as a move (its `buttons`), not as a press.
      if ((e.buttons & 2) !== 0 && cancelledBySecondary()) return;
      if (!collector.active) {
        const p = sample(e);
        hoverAt = [p.x, p.y];
        // The scene family (a scene tool in the Camera view; the Top and Side views always): the scene tools' cursor
        // over the answer's furniture and frame markers (05 line 359; design note 4 §3.2; M6 C6.1b).
        const sc = model?.scene ?? null;
        const vt = sc?.viewType ?? windowType.current;
        if ((vt === 'camera' && sceneFamily) || vt === 'top' || vt === 'side') {
          const st = sc?.staging ?? null;
          const toView = vt === 'camera' ? (sc?.camera?.cameraToView ?? null) : null;
          const markers = (st?.markers ?? []).map((m) =>
            toView ? apply(toView, m.at[0], m.at[1]) : ([m.at[0], m.at[1]] as [number, number]),
          );
          canvas.style.cursor = boneToolUnavailable(vt, sceneTool)
            ? 'not-allowed'
            : ((st?.shadow ? shadowCursor(st.shadow, [p.x, p.y]) : null) ??
              sceneCursor(st?.furniture ?? null, markers, [p.x, p.y]));
          return;
        }
        if (style.tool === 'text' && !(model?.scene?.viewType === 'camera' && sceneFamily)) {
          // The Text tool's cursor (design note 5 §4): resize over a width handle, move over a frame, the I-beam inside.
          canvas.style.cursor = textCursor(
            model?.scene?.textEdit ?? null,
            model?.scene?.textBoxes ?? null,
            d2v,
            [p.x, p.y],
          );
          return;
        }
        const bt = boxTool();
        if (bt) {
          const tb = model?.scene?.toolBox ?? null;
          canvas.style.cursor = toolBoxCursor(
            bt,
            tb?.tool === bt ? tb.box : null,
            d2v,
            [p.x, p.y],
            e.altKey,
            tb?.locked ?? false,
          );
          return;
        }
        if (contourActive()) {
          // The Contour Editor's cursor (design note 3 §4).
          const temp = mac ? e.metaKey : e.ctrlKey || e.metaKey;
          canvas.style.cursor = contourCursor(model?.scene?.contours ?? null, d2v, [p.x, p.y], temp);
          return;
        }
        // Hovering: the Select tool's cursor over its handles and inside the box (frame-loop note §7.3).
        const b = style.tool === 'select' ? (model?.scene?.selection?.bounds ?? null) : null;
        canvas.style.cursor = selectionCursor(selection.handles, b, d2v, [p.x, p.y]);
        return;
      }
      // Input-to-ink counts from the sample's arrival at the page (plan §6: "sample received").
      metrics?.sample(performance.now());
      const list = typeof e.getCoalescedEvents === 'function' ? e.getCoalescedEvents() : [];
      collector.move((list.length > 0 ? list : [e]).map(sample));
      // Drawn at every move: at the press a shape or a marquee has no extent yet, and so nothing to show.
      if (!navigates) gestureDrawn(collector.points, collector.by);
      if (previewKind === 'envelope' || previewKind === 'reposition') {
        // The preview's map (design note 4 §6): the kernel's rule in drawing units through the press mapping; the
        // marquee of a Perspective drag off its handles stays.
        const s = sample(e);
        const tp = toolPress;
        const v2d = tp ? invert(tp.d2v) : null;
        if (tp && press && v2d && !tp.locked && (tp.handle || tp.tool === 'repositionAll')) {
          const next = toolPreview(tp, apply(v2d, press.p[0], press.p[1]), apply(v2d, s.x, s.y));
          if (next || toolMap) viewVersion++;
          toolMap = next;
          if (next) overlay = null;
        }
      } else if (previewKind === 'contour') {
        // The preview (design note 3 §6): the strokes the command will change, drawn from the affected segments only;
        // a drag on nothing keeps its marquee.
        const s = sample(e);
        const c = model?.scene?.contours ?? null;
        // A press that stays within the kernel's click slop is a click: no preview (design note 3 §6).
        const p0 = press?.p;
        if (contourPress && p0 && !contourPress.dragged)
          contourPress.dragged = collector.points.some(
            (q) => Math.hypot(q[0] - p0[0], q[1] - p0[1]) > CLICK_SLOP_PX,
          );
        if (contourPress?.target && contourPress.dragged && c && press && !c.locked) {
          const d = drawingDelta(contourPress.d2v, press.p, [s.x, s.y]);
          const drawn = d ? drawContourPreview(contourPreview(c, contourPress, d), d2v) : null;
          overlay = drawn?.tris ?? null;
          contourDrawn = drawn ? { anchors: drawn.anchors, segments: drawn.segments } : null;
          viewVersion++;
        } else if (contourPress?.target) {
          overlay = null;
        }
      } else if (previewKind === 'fill') {
        const s = sample(e);
        if (scenePress) {
          fillAsk ??= fillAsker(scenePress);
          fillAsk.ask({ x: s.x, y: s.y, samples: collector.points.map(([x, y]) => [x, y]) });
        }
      } else if (previewKind) {
        const s = sample(e);
        if (
          previewKind === 'scene' &&
          isMotionPointGrab(pressGrab) &&
          engine.scenePathPreview &&
          scenePress
        ) {
          motionAsk ??= motionAsker(scenePress);
          motionAsk.ask([s.x, s.y]);
        }
        // A bone drag previews in the Camera view (the bone tools act there only, 05 line 967). The newest move is kept
        // for a press not yet answered (F-137 item 3); the stroke's points go with each ask, so the kernel tells a click
        // from a drag by the release's own rule (F-137 item 4; design note 13 §11).
        if (previewKind === 'scene') {
          boneFeed.move({
            x: s.x,
            y: s.y,
            modifiers: [
              ...(e.shiftKey ? ['shift'] : []),
              ...(e.altKey ? ['alt'] : []),
              ...(e.ctrlKey ? ['ctrl'] : []),
              ...(e.metaKey ? ['meta'] : []),
            ],
          });
        }
        // A recording acts in the Camera view only (the Top and Side views refuse it, 05 §14.4): no dots elsewhere.
        if (
          previewKind === 'scene' &&
          model?.scene?.viewType === 'camera' &&
          isRecordPress(pressTool, pressGrab) &&
          engine.recordDots &&
          scenePress
        ) {
          recordAsk ??= recorder(scenePress);
          recordAsk.ask(recordSamples(collector.sofar));
        }
        movedTo = [s.x, s.y];
        holdShadow(movedTo);
        const next = previewAt([s.x, s.y]);
        if (next || preview) viewVersion++;
        preview = next;
        // A drag the preview shows needs no marquee or ink of its own.
        if ((preview && previewKind !== 'grab') || shadowHeld) overlay = null;
      }
    };
    // The `contextmenu` event: a secondary click (at release on Windows, at the press on macOS), the context-menu key or
    // Shift+F10 with the view focused. It opens the family the view runs now: the Camera view's scene family while a
    // scene tool runs, the Top and Side views' always, else the Drawing family (02 §4.4 line 293).
    const onMenu = (e: MouseEvent) => {
      e.preventDefault();
      const press = secondary;
      secondary = null;
      if (menuSpent) {
        menuSpent = false;
        return;
      }
      if (collector.active) return;
      if (press && Math.hypot(e.clientX - press.x, e.clientY - press.y) > MENU_DRAG_PX) return;
      const type = model?.scene?.viewType ?? windowType.current;
      // The Top and Side views show no drawing plane: their menu is always the scene family's (M6 C6.1).
      const family =
        type === 'top' || type === 'side' || (type === 'camera' && sceneFamily) ? 'scene' : 'drawing';
      const fm = model?.scene?.fillMapping ?? null;
      openMenu.current({
        at: menuAt({ clientX: e.clientX, clientY: e.clientY, currentTarget: el }),
        family,
        ids: [...selectedIds],
        ...(family === 'drawing' && editTextureActive()
          ? { fill: fm ? { drawingId: fm.drawingId, objectId: fm.objectId } : null }
          : {}),
      });
    };
    // The pointer's last position over this canvas, for View › Centre on Pointer (01 line 595; C61C-R1-01): at most every
    // 80 ms while it moves, and its last position when it leaves (kept: the native menu is chosen off the canvas).
    let pointerReportedAt = 0;
    const reportPointer = (e: PointerEvent, last: boolean) => {
      const now = performance.now();
      if (!last && now - pointerReportedAt < 80) return;
      pointerReportedAt = now;
      const p = sample(e);
      void engine.report({ viewPointer: { viewId, at: [p.x, p.y] } }).catch(() => undefined);
    };
    const onPointerLeave = (e: PointerEvent) => {
      reportPointer(e, true);
    };
    const onUp = (e: PointerEvent) => {
      if (!collector.pressed) return;
      setRecordingHeld(false);
      const req = collector.up(sample(e));
      if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
      // A Polyline between its clicks stays one gesture in progress (the modal state stays reported).
      if (!req) return;
      metrics?.released(performance.now(), model?.version ?? 0);
      commit(req);
    };
    const onDouble = (e: MouseEvent) => {
      const s = sample(e as PointerEvent);
      // The Text tool's double click selects the word (02 §7.6) and the Zoom tool's resets the zoom (02 line 659;
      // C61C-R2-02): a request of its own, after the second click's; the kernel decides whether the Zoom tool acts here.
      const req =
        collector.doubleClick(s) ??
        (style.tool === 'text' || style.tool === 'zoom' ? collector.lone(s) : null);
      if (!req) return;
      commit(req);
    };
    const onCancel = () => {
      // Only a pressed gesture loses anything to a lost capture: a Polyline between clicks holds no capture.
      if (collector.pressed) loseGesture();
    };
    // Alt's key events are never prevented here (ruling F-138 item 3, design note 13 §2): Windows keeps the native menu
    // bar asleep after Alt held through a pointer gesture, and a prevented release left the window's Alt state stale.
    // The alternate key's release restores the cursor over a side (design note 4 §2).
    const onAltUp = (e: KeyboardEvent) => {
      const bt = boxTool();
      if (!bt || !hoverAt || collector.active || e.key !== 'Alt') return;
      const tb = model?.scene?.toolBox ?? null;
      canvas.style.cursor = toolBoxCursor(
        bt,
        tb?.tool === bt ? tb.box : null,
        d2v,
        hoverAt,
        false,
        tb?.locked ?? false,
      );
    };
    const onKey = (e: KeyboardEvent) => {
      // The menu a key opens is never the one a cancelled gesture is still owed.
      if (e.type === 'keydown') menuSpent = false;
      const bt = boxTool();
      if (bt && hoverAt && !collector.active && e.key === 'Alt') {
        const tb = model?.scene?.toolBox ?? null;
        canvas.style.cursor = toolBoxCursor(
          bt,
          tb?.tool === bt ? tb.box : null,
          d2v,
          hoverAt,
          e.type === 'keydown',
          tb?.locked ?? false,
        );
      }
      if (e.key === 'Escape' && collector.active) {
        e.preventDefault();
        cancelGesture();
      }
      // The arrow keys in a focused scene view (05 line 350; design note 4 §4; M6 C6.1b): the staging selection moves
      // by one view pixel's parent-space delta of the answer's `nudge` (ten with Shift, the coarse modifier), one step
      // per press, keyed while a keyframing scene tool is current, else static (as the GUI's flip). The view is the
      // active one and has the keyboard (the focus in it, or nowhere); a text field keeps its arrows (D-69).
      const dir = NUDGE_KEYS[e.key];
      if (dir && e.type === 'keydown' && !e.defaultPrevented && !collector.active) {
        const vt = model?.scene?.viewType ?? windowType.current;
        const sceneView = (vt === 'camera' && sceneFamily) || vt === 'top' || vt === 'side';
        const target = e.target;
        const here = target === document.body || (target instanceof Node && el.contains(target));
        const nudge = model?.scene?.staging?.nudge ?? null;
        if (
          sceneView &&
          here &&
          activeView === viewId &&
          !isTextEntry(target) &&
          !e.ctrlKey &&
          !e.metaKey &&
          !e.altKey &&
          nudge &&
          selectedIds.size > 0
        ) {
          e.preventDefault();
          const k = e.shiftKey ? 10 : 1;
          const along = (axis: 'x' | 'y' | 'z') => (dir[0] * nudge.right[axis] + dir[1] * nudge.up[axis]) * k;
          const keyed = ['transform', 'rotate', 'skew', 'scale'].includes(sceneTool);
          // The reference names no nodes: the kernel completes them from the staging selection, resolved in peg-only
          // mode by the resolution a press uses, and refuses a child without a peg with the press's reason (ruling
          // F-45 item 2, C61B-R1S-02; F-46 item 1: the same words on the status line).
          const ref = {
            target: keyed ? 'key' : 'static',
            relative: true,
            position: { x: along('x'), y: along('y'), z: along('z') },
          };
          void engine
            .availability([{ commandId: 'anim.transform.set', params: ref }])
            .then(([a]) => {
              if (!a) return;
              if (!a.enabled) {
                const reason = a.reason ?? '';
                actionsRef.current.refused(
                  { code: 'command.disabled', message: reason, details: { reason } },
                  'anim.transform.set',
                );
                return;
              }
              void actionsRef.current.run('anim.transform.set', a.params as Record<string, unknown>);
            })
            .catch(() => undefined);
        }
      }
      // Enter ends an open Polyline (02 §7.2.5).
      if (e.key === 'Enter' && collector.active && !collector.pressed) {
        const req = collector.end();
        if (req) {
          e.preventDefault();
          commit(req);
        }
      }
    };
    // The window losing focus between a Polyline's clicks discards it (no capture is held between clicks).
    const onBlur = () => {
      if (collector.active && !collector.pressed) cancelGesture();
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      commit(collector.wheel(sample(e), e.deltaY));
    };
    canvas.addEventListener('pointerdown', onDown);
    canvas.addEventListener('pointermove', onMove);
    canvas.addEventListener('pointerup', onUp);
    canvas.addEventListener('pointerleave', onPointerLeave);
    const onSpace = (e: KeyboardEvent) => {
      if (e.code !== 'Space' && e.key !== ' ') return;
      const t = e.target as HTMLElement | null;
      const typing = t !== null && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));
      if (e.type === 'keydown' && !typing) spaceHeld = true;
      else if (e.type === 'keyup') spaceHeld = false;
    };
    const onSpaceBlur = () => {
      spaceHeld = false;
    };
    window.addEventListener('keydown', onSpace, true);
    window.addEventListener('keyup', onSpace, true);
    window.addEventListener('blur', onSpaceBlur);
    canvas.addEventListener('pointercancel', onCancel);
    canvas.addEventListener('lostpointercapture', onCancel);
    canvas.addEventListener('wheel', onWheel, { passive: false });
    canvas.addEventListener('dblclick', onDouble);
    el.addEventListener('contextmenu', onMenu);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onAltUp, true);
    window.addEventListener('blur', onBlur);
    const onGeneration = (e: Event) => {
      const g = (e as CustomEvent<unknown>).detail;
      if (typeof g === 'number') adoptGeneration(g);
    };
    window.addEventListener(GENERATION_EVENT, onGeneration);
    window.addEventListener(PATH_PREVIEW_EVENT, onPathPreview);
    // A slider's held value (M7 design note 5 §5.1): it is in the next scene answer, and no document change tells of it.
    const onEffectHolding = () => {
      heldWaits = heldBehind = true;
    };
    window.addEventListener(EFFECT_HOLDING_EVENT, onEffectHolding);
    const onEffectHeld = (e: Event) => {
      heldWaits = !(e as CustomEvent<EffectHeldNotice>).detail.newest;
      if (model?.scene?.viewType === 'camera') model.markDirty();
    };
    window.addEventListener(EFFECT_HELD_EVENT, onEffectHeld);
    refreshTool();
    refreshSceneTool();
    refreshActiveView();
    refreshSelectedIds();
    let unlistenAgent: (() => void) | null = null;
    void engine
      .onAgentInput((input) => {
        // Routed on another engine generation than the one this window follows: dropped (D-7b).
        if (input.viewId === viewId && input.generation === engine.generation()) agentQueue.push(input);
      })
      .then((u) => {
        if (stopped) u();
        else unlistenAgent = u;
      });

    onReady?.({
      setOverlay(t) {
        overlay = t;
      },
      mapping: () => d2v,
      renderer: () => renderer,
      model: () => model,
    });

    return () => {
      stopped = true;
      unregisterTrip?.();
      effects.forget();
      // A window closing mid-gesture commits nothing (D-7a); an agent gesture it was playing is aborted.
      cancelGesture();
      if (measureTimer) clearInterval(measureTimer);
      if (playing) void engine.gestureAbort(playing.input.requestId).catch(() => undefined);
      for (const q of agentQueue.splice(0)) void engine.gestureAbort(q.requestId).catch(() => undefined);
      unlistenAgent?.();
      LIVE_CANVASES.get(viewId)?.delete(reportMounted);
      reportPresence(false);
      canvas.removeEventListener('pointerdown', onDown);
      canvas.removeEventListener('pointermove', onMove);
      canvas.removeEventListener('pointerup', onUp);
      canvas.removeEventListener('pointerleave', onPointerLeave);
      window.removeEventListener('keydown', onSpace, true);
      window.removeEventListener(PATH_PREVIEW_EVENT, onPathPreview);
      window.removeEventListener(EFFECT_HOLDING_EVENT, onEffectHolding);
      window.removeEventListener(EFFECT_HELD_EVENT, onEffectHeld);
      pageAsk?.stop();
      window.removeEventListener('keyup', onSpace, true);
      window.removeEventListener('blur', onSpaceBlur);
      canvas.removeEventListener('pointercancel', onCancel);
      canvas.removeEventListener('lostpointercapture', onCancel);
      canvas.removeEventListener('wheel', onWheel);
      canvas.removeEventListener('dblclick', onDouble);
      el.removeEventListener('contextmenu', onMenu);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onAltUp, true);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener(GENERATION_EVENT, onGeneration);
      cancelAnimationFrame(raf);
      ro?.disconnect();
      unlisten?.();
      onReady?.(null);
      // The preview's parts are dropped while the renderer is alive; a commit answering later acts on nothing.
      life.unmount();
      renderer?.destroy();
    };
  }, [engine, viewId, onReady]);

  return (
    <div
      ref={host}
      className="view-canvas"
      tabIndex={0}
      aria-label="Canvas"
      data-tt-role="canvas"
      data-tt-id={`${viewId}.canvas`}
    >
      <canvas ref={canvasRef} className="view-canvas-surface" />
      {notice && (
        <div
          className="view-canvas-notice"
          role="status"
          data-tt-role="text"
          data-tt-id={`${viewId}.skinNotice`}
        >
          {notice}
        </div>
      )}
      {particlesNotice && (
        <div
          className={`view-canvas-notice view-canvas-notice-wrap${notice ? ' view-canvas-notice-second' : ''}`}
          role="status"
          data-tt-role="text"
          data-tt-id={`${viewId}.particlesNotice`}
        >
          {particlesNotice}
        </div>
      )}
      {effectsLabel && (
        <div
          className="view-canvas-notice view-canvas-notice-low"
          role="status"
          data-tt-role="text"
          data-tt-id={`${viewId}.effectsNotice`}
        >
          {effectsLabel}
        </div>
      )}
      <TextEditor
        session={editor?.session ?? null}
        focused={editor?.focused ?? false}
        mac={isMac()}
        send={(input, at) => {
          metricsRef.current?.keyed(at, modelVersion.current);
          metricsRef.current?.keyStage('sent', performance.now());
          void engine
            .textInput(input)
            .then(() => metricsRef.current?.keyStage('answer', performance.now()))
            .catch(() => undefined);
        }}
        readText={async () => {
          const s = editor?.session;
          if (!s) return '';
          const env = await engine.run('draw.drawing.get', { drawingId: s.drawingId, flatten: true }).done;
          const nodes =
            (env.result as { nodes?: { id?: unknown; text?: unknown }[] } | undefined)?.nodes ?? [];
          const n = nodes.find((x) => x.id === s.textId);
          return typeof n?.text === 'string' ? n.text : '';
        }}
      />
      {menu && (
        <ContextMenu
          id={`${viewId}.${menu.family}Menu`}
          label={menu.family === 'scene' ? 'Scene' : 'Drawing'}
          at={menu.at}
          groups={
            menu.family === 'scene'
              ? sceneMenu(menu.ids)
              : menu.fill !== undefined
                ? [fillMappingItems(menu.fill), ...DRAWING_MENU]
                : DRAWING_MENU
          }
          onClose={() => {
            setMenu(null);
          }}
        />
      )}
    </div>
  );
}
