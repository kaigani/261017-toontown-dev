// The canvas's pull loop (M4 C4.2b; design note 1 §9, note 2 §1; invariants T1, T2, T3, T6, F1, F2).
//
// The frame step is synchronous: IPC answers arrive through promise callbacks into an inbox, and `frame()` only reads
// the inbox, so no frame waits on IPC (F2). Each frame applies inbox work oldest first until its budget is spent (4 ms
// of decode and upload by default), always at least one item so the stream progresses; the rest waits for the next
// frame (F1). Every scene is a full state, so a newer one replaces an older one (T2); at most one scene request and
// one load per drawing are in flight (T3: bound 1). A payload of another generation or of a revision other than the
// latest scene's is discarded and asked for again (T1, T6).

import { bucketOf } from './bucket';
import { decodeDrawing, type DecodedDrawing, DRAWING_PREFIX, FormatError } from './format';
import { decodeSkin, deformSkin, prepareSkin, skinDrawing, type PreparedSkin } from './skin';
import { compose, scaleOf } from './geometry';
import { ParticleStore, type ParticleHost, type ParticleSink } from './particleStore';
import { stringifyWireJson } from '../ipc/wireJson';
import {
  assembleSceneAnswer,
  heldOf,
  knownOf,
  parseSceneAnswer,
  residentKey,
  skinOutlineKey,
  skinKey,
  type HeldParts,
  type Matrix,
  type SceneSkeleton,
  type Scene,
  type SceneAnswer,
  type SceneEntry,
} from './scene';

export interface CanvasHost extends ParticleHost {
  canvasScene(viewId: string, known?: Record<string, unknown>): Promise<unknown>;
  /** The last scene answer's arrival (epoch ms), decode time and size, when the host measures it (C6.1c step (b)). */
  sceneDecode?(): { receivedAt: number; decodeMs: number; bytes: number } | null;
  /** `skin`: an outline entry's deformed outline (§19.7), refused with `canvas.stale` when the pose moved on. */
  canvasLoad(
    drawingId: string,
    bucket: number,
    outline: boolean,
    fastPencil: boolean,
    part?: 'all',
    skin?: { elementId: string; pose: string },
  ): Promise<ArrayBuffer>;
  /** A skin entry's TTSK payload (form 1.9, §19.4): refused with `canvas.stale` when the stamp moved on, `canvas.pending`
   *  while its job runs. Absent: ready skin entries are not drawn. */
  canvasSkin?(elementId: string, stamp: string): Promise<ArrayBuffer>;
}

/** Where decoded drawings go (a back end, or a recording double in tests), by resident key (`residentKey`). */
export interface ResidentSink extends Partial<ParticleSink> {
  upload(key: string, drawing: DecodedDrawing): void;
  drop(key: string): void;
  /** A skin's deformed vertices (design note 13 §4): `3 × vertexCount` floats, 12-byte vertices (x, y, unused) in the
   *  skeleton's drawing units, in its payload's vertex order, for the resident `key` uploaded with `skin`. */
  deform?(key: string, positions: Float32Array): void;
}

/** How long a scene waits for its particles, in milliseconds: the canvas keeps the frame it has, so they never lag behind
 *  the rest (design note 7 §3.3). After it the scene shows with the last particles it has. */
export const PLACES_WAIT_MS = 100;

export interface Clock {
  now(): number;
}

export interface Resident {
  /** The revision it was loaded at (u64, exact: compared as `bigint`, never rounded). */
  rev: bigint;
  bucket: number;
  /** The palette stamp of the scene answer it was asked for (gradient and texture slots resolve at load, in the scene's
   *  style): never a newer answer's, which the payload may have been built before (ruling G-27 item 1). */
  stamp: number;
  /** Has gradient or texture slots, so it reloads on a palette change. */
  paletteBound: boolean;
  bytes: number;
  /** A skin's payload key (form 1.9): the resident is current while the entry's `skin.stamp` equals it. */
  skinStamp?: string;
}

export interface FrameStats {
  /** Inbox items applied this frame. */
  applied: number;
  /** Inbox items left for the next frame. */
  carried: number;
  /** Milliseconds spent applying. */
  spentMs: number;
  /** Requests issued this frame. */
  requested: number;
}

/** One scene answer's trip (M6 C6.1c step (b), `--canvas-metrics` only): the page's times and the host's, all in
 *  epoch milliseconds of this machine (the page's `performance.timeOrigin` plus its clock, the host's system clock). */
export interface SceneTrip {
  /** The page asked (`canvas_scene` sent). */
  askedAt: number;
  /** The decoded answer reached the model. */
  arrivedAt: number;
  /** `parseSceneAnswer` finished. */
  parsedAt: number;
  /** The model took the answer in a frame (the swap began) and finished it. */
  swapStartAt: number;
  swapEndAt: number;
  /** The host's own times (`trip` of the answer, microseconds converted to milliseconds), when it sent them. */
  host: Record<string, number> | null;
  /** The page's arrival before the decode (epoch ms), the decode's time and the answer's bytes. */
  decode: { receivedAt: number; decodeMs: number; bytes: number } | null;
}

type InboxItem =
  | {
      kind: 'scene';
      answer: SceneAnswer;
      trip?: Omit<SceneTrip, 'swapStartAt' | 'swapEndAt'>;
      /** F-75: brought by the window's commit trip, not by this model's own request (which may still be in flight). */
      pushed?: true;
      /** It waits for its particles: the next answer may be asked for meanwhile. */
      freed?: true;
    }
  | { kind: 'load'; key: string; drawingId: string; outline: boolean; bucket: number; bytes: ArrayBuffer }
  | { kind: 'skin'; key: string; elementId: string; stamp: string; bytes: ArrayBuffer }
  | {
      kind: 'failed';
      what: string;
      error: unknown;
      skin?: { key: string; stamp: string };
      /** A deformed outline's resident key (§19.7). */
      skinOutline?: string;
    };

/** A refusal's text, for its code (`canvas.stale`, `canvas.pending`). */
function refusalText(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

/** The host's trip times of an answer (`trip`: epoch microseconds, `--canvas-metrics` only) in epoch milliseconds. */
function hostTrip(v: unknown): Record<string, number> | null {
  const t = typeof v === 'object' && v !== null ? (v as Record<string, unknown>)['trip'] : undefined;
  if (typeof t !== 'object' || t === null) return null;
  const out: Record<string, number> = {};
  for (const [k, x] of Object.entries(t as Record<string, unknown>))
    if (typeof x === 'number') out[k] = x / 1000;
  return out;
}

export class CanvasModel {
  readonly viewId: string;
  private readonly host: CanvasHost;
  private readonly sink: ResidentSink;
  private readonly clock: Clock;
  readonly budgetMs: number;

  private dirty = true;
  private sceneInFlight = false;
  private readonly loading = new Map<string, number>();
  private inbox: InboxItem[] = [];
  private generation: bigint | null = null;
  private bucket = 0;
  scene: Scene | null = null;
  readonly resident = new Map<string, Resident>();
  /** Bumped whenever `resident` changes (the window's summary is rebuilt only then). */
  residentVersion = 0;
  /** Failures seen (decode refusals, host errors), newest last, at most 20. */
  readonly failures: string[] = [];
  /** Payloads discarded for a stale generation or revision. */
  discarded = 0;
  /** The largest number of requests in flight at once (T3). */
  peakInFlight = 0;
  /** Bumps whenever what the scene draws changed (a back end redraws its static layers then). */
  version = 0;
  /** Bumps at every scene answer taken, also one whose picture is the one shown: the current element may be another, and
   *  with it what is read beside the answer (the drawing's mapping; ruling G-52 item 1). */
  answers = 0;
  /**
   * The latest `version` at which every drawing of the scene was resident at the scene's revision and the current
   * bucket: what the window shows is then the committed state. A new scene revision bumps `version` at once (the
   * old geometry stays drawn until its reload arrives, T1); `settledVersion` follows only when the reload is drawn,
   * so the gesture overlay is kept and release-to-committed is timed until then (C42B-R1-04: no frame without the
   * committed stroke).
   */
  settledVersion = 0;
  /** The document revision of the scene last fully resident (with `settledVersion`; C43B-R3S-02, ruling D-48): a
   *  gesture's preview goes only when this reaches the revision its commit answered with. */
  settledDocumentRev: bigint | null = null;
  /** Bumps whenever the selection or the drawing pivot changed (only the overlay is rebuilt then; note 2 §7.1). */
  selectionVersion = 0;
  private selectionText = '';
  /** `display.fastPencilRendering` (01 §7.2; read at the canvas's start, its "restart"): every load asks for it. */
  fastPencil = false;
  /** Called after each upload: the resident key, its bytes, and request-to-upload milliseconds (measurements). */
  onLoaded: ((key: string, bytes: number, ms: number) => void) | null = null;
  /** The canvas left a project for another opening: what it holds of a gesture is the old project's. */
  onProject: (() => void) | null = null;
  /** Called when each scene answer arrives: request-to-arrival milliseconds (measurements, E-C1: delivery). */
  /** A scene answer arrived: its request-to-arrival time, and the parse of the decoded answer on the page's thread
   *  (M6 C6.1b: the Top view's navigation budget names where the time between frames goes). */
  onScene: ((ms: number, parseMs: number) => void) | null = null;
  /** Each scene answer's trip in its parts, once the model has taken it (C6.1c step (b); measurements only). */
  onTrip: ((trip: SceneTrip) => void) | null = null;
  private sceneAskedAt = 0;
  /** The particles' places and pictures (form 1.12, §25); null for a sink that draws none. */
  readonly particles: ParticleStore | null = null;
  /** Device pixels a view pixel: how fine the particles' pictures are asked for. */
  pixelRatio = 1;
  /** Since when a scene waits for its particles. */
  private waitingSince: number | null = null;
  /** The parts of the last answer the canvas holds (form 1.4, docs/canvas-format.md §13), asked by stamp. */
  private held: HeldParts = { paths: new Map(), segments: null };
  private readonly requestedAt = new Map<string, number>();
  /** The palette stamp of the scene each load in flight was asked for. */
  private readonly requestedStamp = new Map<string, number>();
  /** Each resident skin's prepared payload, its stamp, its deformed-vertex buffer and the skeleton plane it was last
   *  deformed for (design note 13 §4; `null` before its first deformation). */
  private readonly skins = new Map<
    string,
    { prep: PreparedSkin; skeletonId: string; stamp: string; out: Float32Array; plane: Matrix | null }
  >();
  /** Skin stamps refused since the last scene answer (`canvas.pending`, `canvas.stale`): not asked again until a new
   *  answer names them. */
  private readonly skinRefused = new Map<string, string>();
  /** Skin stamps whose load failed (any other refusal, a payload the decoder refuses, a transport failure; §19.2, F-127
   *  item 6): drawn undeformed through their entry's `matrix` and never asked again; a new stamp is asked as usual. */
  private readonly skinFailed = new Map<string, string>();
  /** Deformed outlines (§19.7; F-126) by resident key, which names the pose: refused as stale since the last scene
   *  answer (asked again only if a new answer names the pose), failed (never asked again: drawn undeformed), and the
   *  last pose loaded per drawing and element (drawn while a new pose loads). */
  private readonly outlineRefused = new Set<string>();
  private readonly outlineFailed = new Set<string>();
  private readonly outlineHeld = new Map<string, string>();
  /** A bone drag's preview while it lasts (design note 13 §11, §12): applied again to a scene answer that arrives
   *  meanwhile. `null` when no preview is drawn. */
  private preview: SkinPreview | null = null;
  /** The outline entries a preview gave its pose (design note 13 §12), with the answer's pose to restore at its end. */
  private readonly outlineFrom = new Map<SceneEntry, string>();
  /** The last applied scene, as text: an identical answer changes nothing (no redraw, no reload). */
  /** The last composition's text (null: not written yet, `sceneComposition` holds it), its small members' text, and the
   *  composition itself. */
  private sceneText: string | null = '';
  private sceneHead = '';
  private sceneComposition: unknown = null;

  constructor(viewId: string, host: CanvasHost, sink: ResidentSink, clock: Clock, budgetMs = 4) {
    this.viewId = viewId;
    this.host = host;
    this.sink = sink;
    this.clock = clock;
    this.budgetMs = budgetMs;
    const { setPlaces, setSheet } = sink;
    if (setPlaces && setSheet)
      this.particles = new ParticleStore(
        viewId,
        host,
        { setPlaces: setPlaces.bind(sink), setSheet: setSheet.bind(sink) },
        () => clock.now(),
        (what, error) => {
          this.fail(what, error);
        },
        () => {
          this.markDirty();
        },
      );
  }

  /** The highest `documentRev` of a scene answer this model applied or queued (F-75): a change notice at or below it is
   *  already applied, and an answer below it is older than what the view shows. `null` before any, and after a
   *  generation change. */
  private coveredRev: bigint | null = null;
  /** The `buildSeq` of that answer (form 1.7; ruling F-83 item 6): of two answers of the same revision, the one built
   *  later describes the later state. `null` when that answer carried none (an older form). */
  private coveredSeq: bigint | null = null;

  /** The `known` member of this view's next ask (§13.1): the stamps of the parts it holds, or `undefined` (whole). */
  knownStamps(): Record<string, unknown> | undefined {
    return this.held.paths.size > 0 || this.held.segments ? knownOf(this.held) : undefined;
  }

  /** F-75 (design note 4 §8.5): whether a change notice at `rev` is already applied (an answer at or above it). */
  covers(rev: bigint): boolean {
    return this.coveredRev !== null && rev <= this.coveredRev;
  }

  /** The project's opening of that answer (ruling G-47 item 1). Revisions, and the ids made at them, repeat between two
   *  openings with other content, so nothing is compared or kept across them. `null` before any. */
  private coveredOpening: bigint | null = null;
  /** Counts the openings this canvas has left: a load asked for before the last one is dropped when it arrives. */
  private left = 0;
  /** Counts the project notices: an answer asked for before one says nothing of which later change is applied. */
  private notices = 0;

  /** A project was opened or closed (its notice): no later change is taken as applied on the old project's revisions. What
   *  is shown stays until the first answer of the other opening. */
  projectChanged(): void {
    this.notices++;
    this.coveredRev = null;
    this.coveredSeq = null;
    this.markDirty();
  }

  /** The first answer of another opening: everything held is of the project before it, at revisions and ids that may name
   *  other content now. */
  private leaveProject(): void {
    this.left++;
    // What waits is the old project's too. An own request whose answer goes is no longer in flight.
    if (this.inbox.some((i) => i.kind === 'scene' && !i.pushed && !i.freed)) this.sceneInFlight = false;
    this.inbox = this.inbox.filter((i) => i.kind === 'failed' && i.what.endsWith('scene'));
    this.loading.clear();
    this.requestedAt.clear();
    this.requestedStamp.clear();
    this.skinRefused.clear();
    this.outlineFrom.clear();
    this.preview = null;
    this.index = null;
    this.dropAll();
    this.sceneText = '';
    this.sceneHead = '';
    this.settledDocumentRev = null;
    this.coveredRev = null;
    this.coveredSeq = null;
    this.onProject?.();
  }

  /** Notes the opening of an answer that is not older; leaves the project before it when it is another. */
  private follow(opening: bigint | null): void {
    if (opening === null) return;
    const before = this.coveredOpening;
    this.coveredOpening = opening;
    if (before !== null && opening !== before) this.leaveProject();
  }

  /** Whether an answer is older than one this model applied or queued (it is discarded): an earlier opening of a project,
   *  a lower revision of the same opening, or the same revision built earlier (F-83 item 6: the commit trip and a view's
   *  own request are not ordered against each other; the kernel's build sequence orders them). */
  private older({ opening, documentRev: rev, buildSeq: seq }: Scene): boolean {
    if (opening !== null && this.coveredOpening !== null && opening !== this.coveredOpening)
      return opening < this.coveredOpening;
    if (rev === null || this.coveredRev === null) return false;
    if (rev !== this.coveredRev) return rev < this.coveredRev;
    return seq !== null && this.coveredSeq !== null && seq < this.coveredSeq;
  }

  /** Records the newest answer applied or queued: its revision and build sequence. */
  private cover(rev: bigint | null, seq: bigint | null): void {
    if (rev === null) return;
    this.coveredRev = rev;
    this.coveredSeq = seq;
  }

  /**
   * F-75 (design note 4 §8.5): a scene answer the window's commit, undo or redo brought back in its own trip, taken as
   * a trip's answer: assembled from the parts held (R16: a kept part not held asks again whole), parsed, queued for a
   * frame (F2), the drawings it needs asked at once. An older generation's answer, or one below the revision held, is
   * dropped.
   */
  pushAnswer(v: unknown): void {
    let assembled: unknown;
    try {
      assembled = assembleSceneAnswer(v, this.held);
    } catch {
      this.held = { paths: new Map(), segments: null };
      this.markDirty();
      return;
    }
    try {
      const answer = parseSceneAnswer(assembled);
      if (this.generation !== null && answer.generation < this.generation) return;
      if (this.older(answer.scene)) return;
      if (answer.generation === this.generation) this.follow(answer.scene.opening);
      this.held = heldOf(assembled);
      this.cover(answer.scene.documentRev, answer.scene.buildSeq);
      this.inbox.push({ kind: 'scene', answer, pushed: true });
      if (answer.generation === this.generation) this.requestLoadsFor(answer.scene);
    } catch (e) {
      this.inbox.push({ kind: 'failed', what: 'pushed scene', error: e });
    }
  }

  /** A scene answer is asked for, or is to be: what is shown may be older than the engine's. */
  get asking(): boolean {
    return this.dirty || this.sceneInFlight;
  }

  /** An engine event arrived: the composition may have changed. */
  markDirty(): void {
    this.dirty = true;
    // Asked at once rather than at the next frame (release-to-committed, plan §6); applied in a frame as always (F2).
    if (!this.sceneInFlight) this.requestScene();
  }

  /** The engine generation the window follows (D-7b: a restart is a generation change). */
  setGeneration(next: number | bigint): void {
    const generation = BigInt(next);
    if (this.generation === generation) return;
    this.generation = generation;
    this.dropAll();
    // §13.1: a new generation's first ask names no stamps (C61C-R1S-02); the held parts were the old engine's.
    this.held = { paths: new Map(), segments: null };
    this.coveredRev = null;
    this.coveredSeq = null;
    this.coveredOpening = null;
    this.dirty = true;
  }

  /** The zoom bucket the view needs (SI-137); a change reloads every resident drawing at the new bucket. */
  setBucket(bucket: number): void {
    if (bucket === this.bucket) return;
    this.bucket = bucket;
  }

  get currentBucket(): number {
    return this.bucket;
  }

  /**
   * The zoom bucket a resident drawing needs in scene `s`: in the Camera view, the bucket of its largest occurrence
   * (`cameraToView · matrix`; SI-145, CV2: a drawing shown twice is loaded once, at the finer bucket); in the Drawing
   * view, the view's bucket (`setBucket`).
   */
  bucketIn(s: Scene | null, key: string): number {
    if (!s) return this.bucket;
    return this.indexOf(s).buckets.get(key) ?? this.bucket;
  }

  /** A scene's entries by resident key, and each key's bucket (the largest occurrence's, Camera view), computed once
   *  per scene and view bucket: the frame asks for every entry, and a search per entry made a 1,000-element scene's
   *  idle frame quadratic (C4.3b, ruling D-33's measurement). */
  private index: {
    scene: Scene;
    bucket: number;
    entries: Map<string, SceneEntry>;
    buckets: Map<string, number>;
  } | null = null;

  private indexOf(s: Scene): { entries: Map<string, SceneEntry>; buckets: Map<string, number> } {
    if (this.index?.scene === s && this.index.bucket === this.bucket) return this.index;
    const entries = new Map<string, SceneEntry>();
    const buckets = new Map<string, number>();
    const camera = s.viewType === 'camera' ? s.camera : null;
    for (const e of s.entries) {
      const key = residentKey(e);
      const pose = skinOutlineKey(e);
      const keys: [string, Matrix | undefined][] = [
        [key, e.skinOutline && e.drawn ? e.drawn.matrix : e.matrix],
      ];
      if (pose !== null && pose !== key) keys.push([pose, e.skinOutline?.plane]);
      for (const [k, m] of keys) {
        if (!entries.has(k)) entries.set(k, e);
        if (camera && m) {
          const b = bucketOf(scaleOf(compose(camera.cameraToView, m)));
          const best = buckets.get(k);
          buckets.set(k, best === undefined ? b : Math.max(best, b));
        }
      }
    }
    this.index = { scene: s, bucket: this.bucket, entries, buckets };
    return this.index;
  }

  /** Requests in flight (T3). */
  get inFlight(): number {
    return (this.sceneInFlight ? 1 : 0) + this.loading.size;
  }

  private dropAll(): void {
    for (const id of this.resident.keys()) this.sink.drop(id);
    this.resident.clear();
    this.skins.clear();
    this.particles?.leave();
    this.waitingSince = null;
    this.skinFailed.clear();
    this.outlineRefused.clear();
    this.outlineFailed.clear();
    this.outlineHeld.clear();
    this.residentVersion++;
    this.scene = null;
    this.version++;
  }

  private fail(what: string, error: unknown): void {
    const text =
      error instanceof Error ? error.message : typeof error === 'string' ? error : JSON.stringify(error);
    this.failures.push(`${what}: ${text}`);
    if (this.failures.length > 20) this.failures.shift();
  }

  /** This machine's epoch milliseconds on the page's clock (the trip's parts are compared with the host's). */
  private epoch(): number {
    return performance.timeOrigin + this.clock.now();
  }

  private requestScene(): void {
    this.sceneInFlight = true;
    this.sceneAskedAt = this.clock.now();
    const askedAt = this.epoch();
    this.dirty = false;
    const notices = this.notices;
    const known = this.knownStamps();
    this.host.canvasScene(this.viewId, known).then(
      (v) => {
        const arrived = this.clock.now();
        const arrivedAt = this.epoch();
        let assembled: unknown;
        try {
          assembled = assembleSceneAnswer(v, this.held);
        } catch {
          // R16: a kept part the canvas does not hold: everything is asked for again, whole.
          this.held = { paths: new Map(), segments: null };
          this.sceneInFlight = false;
          this.dirty = true;
          return;
        }
        try {
          const answer = parseSceneAnswer(assembled);
          // An answer older than one the commit's trip brought (F-75) is dropped: the view keeps the newer scene.
          if (this.older(answer.scene)) {
            this.sceneInFlight = false;
            return;
          }
          // An older generation's late answer restores nothing (C61C-R1S-02): it is discarded when applied, and its
          // parts are not this engine's.
          if (this.generation === null || answer.generation >= this.generation) {
            this.follow(answer.scene.opening);
            this.held = heldOf(assembled);
            // Asked before a project's notice: the next change is never taken as applied for it.
            if (notices === this.notices) this.cover(answer.scene.documentRev, answer.scene.buildSeq);
          }
          this.onScene?.(arrived - this.sceneAskedAt, this.clock.now() - arrived);
          const trip = this.onTrip
            ? {
                askedAt,
                arrivedAt,
                parsedAt: this.epoch(),
                host: hostTrip(v),
                decode: this.host.sceneDecode?.() ?? null,
              }
            : undefined;
          this.inbox.push({ kind: 'scene', answer, ...(trip ? { trip } : {}) });
          // The drawings this scene needs are asked for at once too; they arrive after the scene in the inbox.
          if (answer.generation === this.generation) this.requestLoadsFor(answer.scene);
        } catch (e) {
          this.inbox.push({ kind: 'failed', what: 'scene', error: e });
        }
      },
      (e: unknown) => this.inbox.push({ kind: 'failed', what: 'scene', error: e }),
    );
  }

  private requestLoad(
    key: string,
    drawingId: string,
    outline: boolean,
    bucket: number,
    stamp: number,
    skin?: { elementId: string; pose: string },
  ): void {
    this.loading.set(key, bucket);
    this.requestedStamp.set(key, stamp);
    this.requestedAt.set(key, this.clock.now());
    const load = skin
      ? this.host.canvasLoad(drawingId, bucket, outline, this.fastPencil, 'all', skin)
      : this.host.canvasLoad(drawingId, bucket, outline, this.fastPencil);
    const left = this.left;
    load.then(
      (bytes) => {
        this.take(left, { kind: 'load', key, drawingId, outline, bucket, bytes });
      },
      (e: unknown) => {
        this.take(left, {
          kind: 'failed',
          what: `load ${key}`,
          error: e,
          ...(skin ? { skinOutline: key } : {}),
        });
      },
    );
  }

  private requestLoadsFor(scene: Scene): void {
    if (this.generation !== null) this.particles?.want(scene, this.generation);
    this.assignDrawn(scene);
    for (const e of scene.entries) this.requestFor(scene, e);
    this.peakInFlight = Math.max(this.peakInFlight, this.inFlight);
  }

  /** Asks for what entry `e` needs and does not have (one request each): the TTRD it is drawn from, and a ready skin's
   *  TTSK payload by its stamp. The number of requests made. */
  private requestFor(scene: Scene, e: SceneEntry): number {
    let n = 0;
    const key = residentKey(e);
    const pose = skinOutlineKey(e);
    if (!this.isSkinKey(e, key) && key !== pose && !this.loading.has(key) && this.wantedIn(scene, key)) {
      this.requestLoad(key, e.drawingId, e.outline, this.bucketIn(scene, key), scene.paletteStamp);
      n++;
    }
    // An outline entry of a ready skin: its deformed outline at its pose (§19.7), the undeformed one meanwhile. One
    // outline load in flight per element: during a bone drag the newest pose is asked when the last load returns
    // (design note 13 §12).
    if (
      pose !== null &&
      e.skinOutline &&
      !this.loading.has(pose) &&
      !this.outlineLoading(e) &&
      this.wantedIn(scene, pose)
    ) {
      this.requestLoad(pose, e.drawingId, true, this.bucketIn(scene, pose), scene.paletteStamp, {
        elementId: e.elementId ?? '',
        pose: e.skinOutline.pose,
      });
      n++;
    }
    const sk = skinKey(e);
    if (this.skinWanted(e) && !this.loading.has(sk) && e.skin) {
      this.requestSkin(sk, e.elementId ?? '', e.skin.stamp);
      n++;
    }
    return n;
  }

  /** Whether a deformed outline of entry `e`'s drawing and element is loading, at any pose. */
  private outlineLoading(e: SceneEntry): boolean {
    const base = `${outlineBase(e)}@`;
    for (const k of this.loading.keys()) if (k.startsWith(base)) return true;
    return false;
  }

  /** Whether `key` is entry `e`'s TTSK resident key (a ready skin entry drawn deformed). */
  private isSkinKey(e: SceneEntry, key: string): boolean {
    return e.skin?.state === 'ready' && !e.outline && key === skinKey(e);
  }

  /** Whether a ready skin entry's payload is still to be asked for: not held at its stamp, not refused since the last
   *  answer, not failed (§19.2). */
  private skinWanted(e: SceneEntry): boolean {
    if (e.skin?.state !== 'ready' || e.outline || !this.host.canvasSkin) return false;
    const key = skinKey(e);
    const stamp = e.skin.stamp;
    return (
      this.skinRefused.get(key) !== stamp &&
      this.skinFailed.get(key) !== stamp &&
      this.skins.get(key)?.stamp !== stamp
    );
  }

  /** Whether entry `e`'s payload failed to load at its stamp (the notice line's third case, §19.2). */
  skinLoadFailed(e: SceneEntry): boolean {
    return e.skin?.state === 'ready' && this.skinFailed.get(skinKey(e)) === e.skin.stamp;
  }

  /**
   * Chooses what each ready skin entry of `s` is drawn from (§19.2; `SceneEntry.drawn`): its payload at its stamp
   * through the skeleton's plane when the answer gives a matrix for every bone; else a payload of an earlier stamp still
   * held, as it was last drawn (F-130 item 1: never deformed by another stamp's matrices, and a missing matrix never
   * becomes the identity); else the drawing's TTRD through the entry's `matrix`, undeformed. A stamp whose load failed
   * takes the TTRD whatever is held (§19.2; ruling F-137 item 1, C63B-R2S-01): the notice says undeformed, and an
   * earlier stamp's deformation is not drawn under it.
   */
  private assignDrawn(s: Scene): void {
    for (const e of s.entries) {
      if (e.outline) {
        this.assignOutline(e);
        continue;
      }
      if (e.skin?.state !== 'ready') continue;
      const key = skinKey(e);
      const k = this.skins.get(key);
      const sk = s.skeletons?.find((x) => x.id === e.skin?.skeletonId);
      const rigid = e.matrix ? { key: e.drawingId, matrix: e.matrix } : undefined;
      const held = k?.plane;
      const failed = this.skinFailed.get(key) === e.skin.stamp;
      if (k?.stamp === e.skin.stamp && sk && sk.d.length >= k.prep.boneCount)
        e.drawn = { key, matrix: sk.plane };
      else if (held && k.stamp !== e.skin.stamp && !failed) e.drawn = { key, matrix: held };
      else if (rigid) e.drawn = rigid;
    }
    if (this.index?.scene === s) this.index = null;
  }

  /**
   * An outline entry's choice (§19.7; F-126): its deformed outline at its pose through the skeleton's plane; while that
   * loads, the last pose loaded for it (as a skin keeps its last vertices, F-130 item 1); with none, or when the pose
   * failed, the drawing's outline payload through `matrix`, undeformed.
   */
  private assignOutline(e: SceneEntry): void {
    delete e.drawn;
    const pose = skinOutlineKey(e);
    if (pose === null || !e.skinOutline || this.outlineFailed.has(pose)) return;
    const base = outlineBase(e);
    if (this.resident.has(pose)) {
      e.drawn = { key: pose, matrix: e.skinOutline.plane };
      this.outlineHeld.set(base, pose);
      return;
    }
    const held = this.outlineHeld.get(base);
    if (held !== undefined && this.resident.has(held)) e.drawn = { key: held, matrix: e.skinOutline.plane };
  }

  /** Drops deformed outlines no entry draws or loads now (a pose replaced by the one just loaded). */
  private dropOutlinesNotShown(s: Scene): void {
    const kept = new Set<string>();
    for (const e of s.entries) {
      kept.add(residentKey(e));
      const pose = skinOutlineKey(e);
      if (pose !== null) kept.add(pose);
      // What is drawn (a held pose while a newer one loads), and the answer's pose a preview will restore.
      if (e.drawn) kept.add(e.drawn.key);
      const from = this.outlineFrom.get(e);
      if (from !== undefined) kept.add(`${outlineBase(e)}@${from}`);
    }
    for (const id of [...this.resident.keys()]) {
      if (id.includes('#outline:') && !kept.has(id)) {
        this.resident.delete(id);
        this.residentVersion++;
        this.sink.drop(id);
      }
    }
  }

  private requestSkin(key: string, elementId: string, stamp: string): void {
    const ask = this.host.canvasSkin?.bind(this.host);
    if (!ask) return;
    this.loading.set(key, 0);
    this.requestedAt.set(key, this.clock.now());
    const left = this.left;
    ask(elementId, stamp).then(
      (bytes) => {
        this.take(left, { kind: 'skin', key, elementId, stamp, bytes });
      },
      (e: unknown) => {
        this.take(left, { kind: 'failed', what: `load ${key}`, error: e, skin: { key, stamp } });
      },
    );
  }

  /** A load's answer, unless the canvas has left the project it was asked for (`left` then). */
  private take(left: number, item: InboxItem): void {
    if (left === this.left) this.inbox.push(item);
    else this.discarded++;
  }

  /**
   * A bone drag's preview (design note 13 §11; ruling F-131 item 1): each resident skin drawn from its payload at its
   * entry's stamp is deformed by the preview's D_i while the preview's stamp for its element is that stamp (a pose
   * drag); otherwise it keeps its vertices (a rest or zone drag: never another stamp's matrices, F-130 item 1). `null`
   * deforms them by the scene answer's again (Escape, or the drag ended). Whether any skin changed.
   */
  previewSkins(p: SkinPreview | null): boolean {
    this.preview = p;
    const s = this.scene;
    if (!s) return false;
    if (!p) {
      const restored = this.restoreOutlines(s);
      if (this.skins.size > 0) this.deformSkins();
      return restored || this.skins.size > 0;
    }
    let changed = this.previewOutlines(s, p);
    for (const [key, k] of this.skins) {
      const e = s.entries.find((x) => x.drawn?.key === key && x.skin?.stamp === k.stamp);
      const sk = p.skeletons.find((x) => x.id === k.skeletonId);
      if (!e?.elementId || p.stamps.get(e.elementId) !== k.stamp || !sk || sk.d.length < k.prep.boneCount)
        continue;
      deformSkin(k.prep, sk.d, k.out);
      this.sink.deform?.(key, k.out);
      changed = true;
    }
    return changed;
  }

  /**
   * A preview's outline poses (design note 13 §12; ruling F-145 item 1): each outline entry of a ready skin the preview
   * names, at an unchanged stamp (a pose drag), takes the preview's pose, the answer's kept for the restore; the usual
   * loading then asks the outline at it. A rest drag's new stamp leaves the outline as the answer drew it, as the fill.
   * Whether any entry changed.
   */
  private previewOutlines(s: Scene, p: SkinPreview): boolean {
    let changed = false;
    for (const e of s.entries) {
      if (!e.outline || !e.skinOutline || !e.elementId) continue;
      const pose = p.outlines?.get(e.elementId);
      const id = e.elementId;
      const stamp = s.entries.find((x) => !x.outline && x.elementId === id && x.skin)?.skin?.stamp;
      if (
        pose === undefined ||
        pose === e.skinOutline.pose ||
        stamp === undefined ||
        p.stamps.get(id) !== stamp
      )
        continue;
      if (!this.outlineFrom.has(e)) this.outlineFrom.set(e, e.skinOutline.pose);
      e.skinOutline = { ...e.skinOutline, pose };
      changed = true;
    }
    if (changed) {
      this.index = null;
      this.assignDrawn(s);
      this.version++;
    }
    return changed;
  }

  /** The preview's end: each outline entry it changed takes the answer's pose again (still resident: never dropped
   *  while kept here). Whether any entry changed. */
  private restoreOutlines(s: Scene): boolean {
    let changed = false;
    for (const [e, pose] of this.outlineFrom) {
      if (e.skinOutline && s.entries.includes(e)) {
        e.skinOutline = { ...e.skinOutline, pose };
        changed = true;
      }
    }
    this.outlineFrom.clear();
    if (changed) {
      this.index = null;
      this.assignDrawn(s);
      this.version++;
    }
    return changed;
  }

  /** Deforms each resident skin whose entry names its stamp by the scene's D_i (05 §13.3 step 4) and hands the
   *  vertices to the back end. A skin held at an earlier stamp, or one the answer gives too few matrices for, keeps its
   *  last vertices (F-130 item 1). */
  private deformSkins(): void {
    const s = this.scene;
    if (!s || this.skins.size === 0) return;
    for (const [key, k] of this.skins) {
      const e = s.entries.find(
        (x) => x.skin?.state === 'ready' && !x.outline && skinKey(x) === key && x.skin.stamp === k.stamp,
      );
      const sk = e ? s.skeletons?.find((x) => x.id === k.skeletonId) : undefined;
      if (!sk || sk.d.length < k.prep.boneCount) continue;
      deformSkin(k.prep, sk.d, k.out);
      k.plane = sk.plane;
      this.sink.deform?.(key, k.out);
    }
  }

  private wanted(key: string): boolean {
    return this.wantedIn(this.scene, key);
  }

  private wantedIn(s: Scene | null, key: string): boolean {
    const e = s ? this.indexOf(s).entries.get(key) : undefined;
    if (!s || !e) return false;
    const r = this.resident.get(key);
    // A ready skin drawn from its payload: what it still needs is the payload at its stamp (`skinWanted`).
    if (this.isSkinKey(e, key)) return this.skinWanted(e);
    // A deformed outline (§19.7): a held pose is never asked again; the current one unless refused or failed.
    if (key.includes('#outline:')) {
      if (key !== skinOutlineKey(e) || this.outlineFailed.has(key) || this.outlineRefused.has(key))
        return false;
    }
    if (!r) return true;
    return (
      r.rev !== e.rev || r.bucket !== this.bucketIn(s, key) || (r.paletteBound && r.stamp !== s.paletteStamp)
    );
  }

  private apply(item: InboxItem): void {
    switch (item.kind) {
      case 'scene': {
        if (!item.pushed && !item.freed) this.sceneInFlight = false;
        this.waitingSince = null;
        const { generation, scene } = item.answer;
        if (this.generation !== null && generation < this.generation) {
          this.discarded++;
          this.dirty = true;
          return;
        }
        if (this.generation !== generation) {
          this.generation = generation;
          this.dropAll();
          this.sceneText = '';
          this.sceneHead = '';
          this.particles?.want(scene, generation);
        }
        // The selection and the drawing pivot are overlay (layer 9): compared apart from the static composition, so a
        // selection change rebuilds the overlay and never redraws layers 1-8 (frame-loop note §7.1).
        // The plane-unit parts (form 1.5) repeat the view-pixel ones and the mapping: not compared (their text would be
        // the paths' whole points again).
        // A skin stamp refused before this answer may be asked again (§19.2: an answer names a stamp ready only when
        // its payload exists).
        this.skinRefused.clear();
        this.outlineRefused.clear();
        this.answers++;
        const { selection, drawingPivot, ...composition } = scene;
        const selectionText = stringifyWireJson({ selection, drawingPivot });
        if (selectionText !== this.selectionText) {
          this.selectionText = selectionText;
          this.selectionVersion++;
        }
        // Form 1.4: a stamped part is compared by its stamp, not its text (the paths are most of a Top view answer).
        const staging = composition.staging;
        const compared = {
          ...composition,
          plane: null,
          // In the small members: what a block shows meanwhile is written beside its draw.
          draws: null,
          // The build sequence differs in every answer (form 1.7): it orders answers and is not part of what is drawn.
          buildSeq: null,
          staging: staging ? { ...staging, paths: staging.paths.map((p) => p.stamp ?? p) } : staging,
          segments: composition.segmentsStamp ?? composition.segments,
        };
        // The small members first (the mapping, the frame, the grid...): when they differ the composition does, and its
        // whole text is not written (measured: a Top view's navigation step changes its mapping every time, and writing
        // the markers and the rest at every answer was a third of the frame's work).
        const head = stringifyWireJson({
          ...compared,
          draws: composition.draws,
          staging: null,
          segments: null,
          cameras: null,
          entries: null,
          colours: null,
        });
        if (head === this.sceneHead && this.scene) {
          const text = stringifyWireJson(compared);
          const before = this.sceneText ?? stringifyWireJson(this.sceneComposition);
          this.sceneText = text;
          this.sceneComposition = compared;
          if (text === before) {
            // The same composition: the scene object (its colours above all) stays; only the overlay's part changes.
            this.scene = { ...this.scene, selection, drawingPivot };
            return;
          }
        } else {
          this.sceneHead = head;
          this.sceneText = null;
          this.sceneComposition = compared;
        }
        this.scene = scene;
        this.deformSkins();
        this.assignDrawn(scene);
        this.particles?.show(scene, generation);
        // A bone drag's preview drawn meanwhile is drawn over the new answer too (design note 13 §12).
        this.outlineFrom.clear();
        if (this.preview) this.previewSkins(this.preview);
        const shown = new Set(scene.entries.map(residentKey));
        for (const id of [...this.resident.keys()]) {
          if (!shown.has(id)) {
            this.resident.delete(id);
            this.skins.delete(id);
            this.residentVersion++;
            this.sink.drop(id);
          }
        }
        this.version++;
        return;
      }
      case 'load': {
        this.loading.delete(item.key);
        let d: DecodedDrawing;
        try {
          d = decodeDrawing(item.bytes);
        } catch (e) {
          this.fail(`load ${item.key}`, e instanceof FormatError ? e : new Error(String(e)));
          if (item.key.includes('#outline:')) this.outlineFailedAt(item.key);
          return;
        }
        // A deformed outline at a pose its entry has moved past (a bone drag's preview, design note 13 §12) is kept
        // for its entry: drawn as the held pose until the newer one arrives.
        const isOutline = item.key.includes('#outline:');
        const entry =
          this.scene?.entries.find((x) => residentKey(x) === item.key || skinOutlineKey(x) === item.key) ??
          (isOutline
            ? this.scene?.entries.find((x) => x.skinOutline && item.key.startsWith(`${outlineBase(x)}@`))
            : undefined);
        const bucketKey = isOutline && entry ? (skinOutlineKey(entry) ?? item.key) : item.key;
        const stale =
          !entry ||
          ((d.flags & 1) === 1) !== item.outline ||
          d.generation !== this.generation ||
          d.rev !== entry.rev ||
          item.bucket !== this.bucketIn(this.scene, bucketKey) ||
          `${DRAWING_PREFIX}${d.drawingUlid}` !== item.drawingId;
        if (stale) {
          // Never shown at another revision (T1) or generation (T6); asked for again when still wanted.
          this.discarded++;
          return;
        }
        const paletteBound = d.slots.some((s) => s.kind !== 'solid');
        this.sink.upload(item.key, d);
        const asked = this.requestedAt.get(item.key);
        if (asked !== undefined) this.onLoaded?.(item.key, d.byteLength, this.clock.now() - asked);
        this.residentVersion++;
        this.resident.set(item.key, {
          rev: entry.rev,
          bucket: item.bucket,
          stamp: this.requestedStamp.get(item.key) ?? 0,
          paletteBound,
          bytes: d.byteLength,
        });
        if (this.scene && isOutline) {
          if (item.key !== skinOutlineKey(entry)) this.outlineHeld.set(outlineBase(entry), item.key);
          this.assignDrawn(this.scene);
          this.dropOutlinesNotShown(this.scene);
        }
        this.version++;
        return;
      }
      case 'skin': {
        this.loading.delete(item.key);
        let d: ReturnType<typeof decodeSkin>;
        try {
          d = decodeSkin(item.bytes);
        } catch (e) {
          // A payload the decoder refuses (S1-S12): the stamp failed, drawn undeformed (§19.2; F-127 item 6).
          this.skinFailed.set(item.key, item.stamp);
          this.fail(`load ${item.key}`, e instanceof Error ? e : new Error(String(e)));
          if (this.scene) this.assignDrawn(this.scene);
          this.version++;
          return;
        }
        const entry = this.scene?.entries.find(
          (x) => x.skin?.state === 'ready' && !x.outline && skinKey(x) === item.key,
        );
        if (!entry) {
          this.discarded++;
          return;
        }
        const skin = entry.skin;
        if (
          skin?.stamp !== d.stamp ||
          d.stamp !== item.stamp ||
          d.generation !== this.generation ||
          `el_${d.elementUlid}` !== item.elementId ||
          `el_${d.skeletonUlid}` !== skin.skeletonId
        ) {
          this.discarded++;
          return;
        }
        this.sink.upload(item.key, skinDrawing(d));
        this.skins.set(item.key, {
          prep: prepareSkin(d),
          skeletonId: skin.skeletonId,
          stamp: d.stamp,
          out: new Float32Array(d.vertexCount * 3),
          plane: null,
        });
        const asked = this.requestedAt.get(item.key);
        if (asked !== undefined) this.onLoaded?.(item.key, d.byteLength, this.clock.now() - asked);
        this.residentVersion++;
        this.resident.set(item.key, {
          rev: entry.rev,
          bucket: 0,
          stamp: this.scene?.paletteStamp ?? 0,
          paletteBound: false,
          bytes: d.byteLength,
          skinStamp: d.stamp,
        });
        this.deformSkins();
        if (this.scene) this.assignDrawn(this.scene);
        this.version++;
        return;
      }
      case 'failed':
        if (item.skin) {
          const text = refusalText(item.error);
          // A skin answer for a stamp no longer current: the scene is asked again (§19.2). One whose job still runs
          // waits for the next answer. Any other refusal or a transport failure: the stamp failed, drawn undeformed
          // through the entry's matrix and not asked again (F-127 item 6); the view carries on.
          if (/\bcanvas\.stale\b/.test(text)) {
            this.skinRefused.set(item.skin.key, item.skin.stamp);
            this.markDirty();
          } else if (/\bcanvas\.pending\b/.test(text)) this.skinRefused.set(item.skin.key, item.skin.stamp);
          else this.skinFailed.set(item.skin.key, item.skin.stamp);
          if (this.scene) this.assignDrawn(this.scene);
          this.version++;
        }
        if (item.skinOutline !== undefined) {
          // A pose no longer the element's: the scene is asked again (§19.7). Any other refusal or a transport failure:
          // the pose failed, drawn undeformed and not asked again.
          // A pose a bone drag's preview asked (one the kernel no longer keeps) asks no new answer: the preview's newer
          // pose is asked next (design note 13 §12).
          if (/\bcanvas\.stale\b/.test(refusalText(item.error))) {
            this.outlineRefused.add(item.skinOutline);
            if (!this.preview) this.markDirty();
          } else this.outlineFailedAt(item.skinOutline);
        }
        if (item.what === 'scene') this.sceneInFlight = false;
        // A pushed answer refused (F-75): the notice for its revision is not covered, so the trip asks as before.
        else if (item.what.startsWith('load ')) this.loading.delete(item.what.slice('load '.length));
        this.fail(item.what, item.error);
        return;
    }
  }

  /** A deformed outline whose load failed: drawn undeformed from now on (§19.7). */
  private outlineFailedAt(key: string): void {
    this.outlineFailed.add(key);
    if (this.scene) this.assignDrawn(this.scene);
    this.version++;
  }

  /** One frame's transport work: apply inbox items within the budget, then issue the requests now needed. */
  frame(): FrameStats {
    const start = this.clock.now();
    let applied = 0;
    const camera = this.scene?.camera ?? this.waitingCamera();
    const device = camera ? scaleOf(camera.cameraToView) * this.pixelRatio : this.pixelRatio;
    if (this.particles?.frame(device, this.budgetMs)) this.version++;
    while (this.inbox.length > 0) {
      if (applied > 0 && this.clock.now() - start >= this.budgetMs) break;
      if (this.waits()) break;
      const item = this.inbox.shift();
      if (item?.kind === 'scene' && item.trip && this.onTrip) {
        const swapStartAt = this.epoch();
        this.apply(item);
        this.onTrip({ ...item.trip, swapStartAt, swapEndAt: this.epoch() });
      } else if (item) this.apply(item);
      applied++;
    }
    const spentMs = this.clock.now() - start;
    let requested = 0;
    if (this.dirty && !this.sceneInFlight) {
      this.requestScene();
      requested++;
    }
    if (this.scene) {
      for (const e of this.scene.entries) requested += this.requestFor(this.scene, e);
    }
    this.peakInFlight = Math.max(this.peakInFlight, this.inFlight);
    if (
      this.scene?.entries.every((e) => {
        const pose = skinOutlineKey(e);
        return !this.wanted(residentKey(e)) && !this.skinWanted(e) && (pose === null || !this.wanted(pose));
      }) &&
      (this.particles?.settled(this.scene) ?? true)
    ) {
      this.settledVersion = this.version;
      this.settledDocumentRev = this.scene.documentRev;
    }
    return { applied, carried: this.inbox.length, spentMs, requested };
  }

  private waitingCamera() {
    const head = this.inbox[0];
    return head?.kind === 'scene' ? head.answer.scene.camera : null;
  }

  /** Whether the scene that is next waits for its particles (§3.3 of design note 7): not longer than `PLACES_WAIT_MS`,
   *  counted from the first that waited, so a view that plays never stands still. A newer scene takes its place, and may
   *  be asked for meanwhile. */
  private waits(): boolean {
    const head = this.inbox[0];
    if (head?.kind !== 'scene' || !this.particles) return false;
    const { scene, generation } = head.answer;
    if (generation !== this.generation || this.particles.ready(scene)) return false;
    this.waitingSince ??= this.clock.now();
    if (this.clock.now() - this.waitingSince >= PLACES_WAIT_MS) return false;
    if (!head.pushed && !head.freed) {
      head.freed = true;
      this.sceneInFlight = false;
    }
    if (this.inbox.slice(1).some((i) => i.kind === 'scene')) {
      this.inbox.shift();
      return this.waits();
    }
    return true;
  }

  /** Resident bytes (design note 1 §5's account). */
  residentBytes(): number {
    let n = 0;
    for (const r of this.resident.values()) n += r.bytes;
    return n;
  }
}

/** A bone drag's preview as the canvas model draws it (design note 13 §11, §12): each skin element's stamp, each skinned
 *  skeleton's plane and D_i, and each selected skin's outline pose. */
export interface SkinPreview {
  stamps: Map<string, string>;
  skeletons: readonly SceneSkeleton[];
  outlines?: Map<string, string>;
}

/** An outline entry's deformed-outline keys' common part: its drawing and element (`skinOutlineKey` adds `@pose`). */
function outlineBase(e: Pick<SceneEntry, 'drawingId' | 'elementId'>): string {
  return `${e.drawingId}#outline:${e.elementId ?? ''}`;
}
