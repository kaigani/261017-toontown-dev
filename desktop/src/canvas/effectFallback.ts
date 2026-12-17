// What a Camera view shows of a scene's effects (M7 C7.2b, design note reviews/M7-design-effects-window.md §7.4): its own
// draw of the kernel's tree, or, when it cannot hold the images that takes or draws them too slowly, the final
// renderer's picture (`canvas_picture`, docs/canvas-format.md §24.6), always with a label. Pure: the canvas tells it
// each frame what it would draw, and it asks for pictures through the function it is given.

import type { Affine } from './geometry';
import type { Scene } from './scene';
import type { ParticlesOver } from './particleStore';
import type { DrawsLimit } from './sceneDraws';

/** A redraw that takes longer than this is a slow one, in milliseconds. */
export const SLOW_MS = 100;
/** So many slow redraws in a row, in a software context, and the view stops drawing the effects itself. */
export const SLOW_REDRAWS = 3;
/** A view that has asked and changes again asks anew once it has been unchanged this long, in milliseconds. */
export const REST_MS = 150;

export type FallbackCause = 'memory' | 'speed';

/** What a back end says of the images the tree's scopes need: `none` (no scope, or no tree), `fits`, `refused` (over the
 *  bound, or the device has no room), or `pending` (the device has not answered yet: the canvas keeps its frame). */
export type ScopeVerdict = 'none' | 'fits' | 'refused' | 'pending';

/** The final renderer's picture of a view: premultiplied RGBA on nothing, the first row on top. */
export interface EffectPicture {
  generation: bigint;
  documentRev: bigint;
  frame: number;
  width: number;
  height: number;
  rgba: Uint8Array;
}

const HEADER = 40;

/** Decodes a `canvas_picture` answer (TTPX, §24.6). Throws `TypeError` naming what it refuses. */
export function decodeEffectPicture(payload: ArrayBuffer): EffectPicture {
  const v = new DataView(payload);
  if (payload.byteLength < HEADER || v.getUint32(0, false) !== 0x54545058) throw new TypeError('TTPX: magic');
  if (v.getUint32(4, true) !== 1) throw new TypeError('TTPX: version');
  const width = v.getUint32(28, true);
  const height = v.getUint32(32, true);
  if (width < 1 || height < 1 || payload.byteLength !== HEADER + width * height * 4)
    throw new TypeError('TTPX: size');
  return {
    generation: v.getBigUint64(8, true),
    documentRev: v.getBigUint64(16, true),
    frame: v.getUint32(24, true),
    width,
    height,
    rgba: new Uint8Array(payload, HEADER),
  };
}

/** What the canvas is about to draw. */
export interface FallbackTick {
  /** What the picture shows (`pictureKey` with the mapping and the size): two equal keys have equal pictures. */
  key: string;
  /** The canvas's size in device pixels. */
  size: string;
  verdict: Exclude<ScopeVerdict, 'pending'>;
  /** It is the particles that were refused, and why; absent or null: the scopes' images. */
  particles?: ParticlesOver | null;
  /** The kernel could not give the tree (`drawsLimit`). */
  limit: DrawsLimit | null;
  /** The back end draws without a graphics device. */
  software: boolean;
  /** The view is not at rest. */
  busy: 'drag' | 'play' | null;
  /** A slider or a shadow field is held at a value this scene does not show yet. */
  behind?: boolean;
  /** Camera output pixels to the canvas's device pixels. */
  toDevice: Affine;
  now: number;
}

/** What it draws. `plain`: the scene without its effects. */
export interface FallbackShown {
  mode: 'tree' | 'picture' | 'plain';
  picture: EffectPicture | null;
  /** The picture's own `toDevice`: where it lies follows the view's since. */
  pictureToDevice: Affine | null;
  label: string | null;
}

const NOT_SHOWN: Record<DrawsLimit, string> = {
  effectNesting: 'they are nested too deep',
  draws: 'the scene has too many drawings under effects',
};
const CAUSE: Record<FallbackCause, string> = {
  memory: 'they need more memory than this view may use',
  speed: 'this display draws them too slowly',
};

const PARTICLES: Record<ParticlesOver, string> = {
  places: 'there are more particles than this view can hold',
  sprites: "the particles' pictures are larger than this view can hold",
};

export class EffectFallback {
  private cause: FallbackCause | null = null;
  /** The size the view had when it was found slow. */
  private slowSize = '';
  private slow = 0;
  private made: { key: string; toDevice: Affine; picture: EffectPicture } | null = null;
  private refusal: { key: string; text: string } | null = null;
  private asked: { key: string; turn: number } | null = null;
  private turn = 0;
  private seen = { key: '', since: 0 };
  /** What the view's own last redraw of the tree showed: kept on screen until the first picture is here. */
  private treeKey = '';

  constructor(
    private readonly ask: () => Promise<EffectPicture>,
    /** The text a person reads for a refused picture; `null` for one a newer request replaced. */
    private readonly refusedText: (e: unknown) => string | null,
  ) {}

  /** The canvas redrew the tree and its scopes in `ms`. */
  redrawn(ms: number, size: string, software: boolean): void {
    if (!software || this.cause) return;
    this.slow = ms > SLOW_MS ? this.slow + 1 : 0;
    if (this.slow < SLOW_REDRAWS) return;
    this.cause = 'speed';
    this.slowSize = size;
  }

  /** Whether a redraw now is timed: only a software context's, while the view draws the effects itself. */
  timed(t: FallbackTick): boolean {
    return t.software && this.cause === null && t.verdict === 'fits';
  }

  frame(t: FallbackTick): FallbackShown {
    if (t.key !== this.seen.key) this.seen = { key: t.key, since: t.now };
    this.judge(t);
    if (!this.cause) {
      this.made = null;
      this.refusal = null;
      this.asked = null;
      this.treeKey = t.key;
      return {
        mode: t.limit ? 'plain' : 'tree',
        picture: null,
        pictureToDevice: null,
        label: t.limit ? `Effects not shown: ${NOT_SHOWN[t.limit]}.` : null,
      };
    }
    this.request(t);
    const why = this.cause === 'memory' && t.particles ? PARTICLES[t.particles] : CAUSE[this.cause];
    const waits = t.busy === 'drag' ? 'not updated while you drag' : 'not updated while it plays';
    if (this.refusal && (this.refusal.key === t.key || !this.made))
      return this.plain(`Effects not shown: ${this.refusal.text}`);
    if (!this.made) {
      // Until the first picture: what the view drew itself stays, if it still is the scene.
      const own = this.cause === 'speed' && this.treeKey === t.key;
      const label = t.busy
        ? `Effects not shown: ${why}. The final render is ${waits.replace('updated', 'made')}.`
        : `The final render of the effects is being made: ${why}.`;
      return own ? { mode: 'tree', picture: null, pictureToDevice: null, label } : this.plain(label);
    }
    const state = t.busy ? `, ${waits}` : t.behind || this.made.key !== t.key ? ', updating' : '';
    return {
      mode: 'picture',
      picture: this.made.picture,
      pictureToDevice: this.made.toDevice,
      label: `Effects shown from the final render${state}: ${why}.`,
    };
  }

  /** Another scene, project or engine, or the view is gone: its picture is never shown for what follows. */
  forget(): void {
    this.turn++;
    this.asked = null;
    this.made = null;
    this.refusal = null;
  }

  private plain(label: string): FallbackShown {
    return { mode: 'plain', picture: null, pictureToDevice: null, label };
  }

  /** The two causes' edges (§7.4's table). */
  private judge(t: FallbackTick): void {
    if (t.verdict === 'refused') {
      this.cause = 'memory';
      this.slow = 0;
      return;
    }
    if (this.cause === 'memory') this.cause = null;
    if (t.verdict === 'none') {
      this.slow = 0;
      this.cause = null;
    }
    if (this.cause === 'speed' && t.size !== this.slowSize) {
      this.cause = null;
      this.slow = 0;
    }
  }

  /** Asks when the view rests and its picture is not the one shown: at once when none is under way, else once the view
   *  has been unchanged for a moment (the kernel then ends the older request). */
  private request(t: FallbackTick): void {
    if (t.busy || this.made?.key === t.key || this.refusal?.key === t.key) return;
    if (this.asked && (this.asked.key === t.key || t.now - this.seen.since < REST_MS)) return;
    const turn = ++this.turn;
    const { key, toDevice } = t;
    this.asked = { key, turn };
    this.ask().then(
      (picture) => {
        if (this.asked?.turn !== turn) return;
        this.asked = null;
        this.refusal = null;
        this.made = { key, toDevice, picture };
      },
      (e: unknown) => {
        if (this.asked?.turn !== turn) return;
        this.asked = null;
        const text = this.refusedText(e);
        if (text === null) return;
        this.refusal = { key, text };
        this.made = null;
      },
    );
  }
}

const keys = new WeakMap<Scene, string>();

/** What of a scene answer the final renderer's picture shows. The selection, the overlays and the colours being chosen
 *  are not in it, nor what a particle block shows until its own places are here. */
export function pictureKey(scene: Scene): string {
  const known = keys.get(scene);
  if (known !== undefined) return known;
  const own = (name: string, v: unknown) => (name === 'drawn' ? undefined : v);
  const key = JSON.stringify(
    [
      String(scene.opening),
      String(scene.documentRev),
      scene.frame,
      scene.draws ?? null,
      scene.entries
        .filter((e) => !e.outline)
        .map((e) => [e.elementId, e.drawingId, String(e.rev), e.matrix, e.opacity, e.effectOnly ?? false]),
    ],
    own,
  );
  keys.set(scene, key);
  return key;
}
