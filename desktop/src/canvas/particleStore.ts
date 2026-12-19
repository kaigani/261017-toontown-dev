// What a Camera view holds of its particles (M7 C7.3b, design note reviews/M7-design-particles-window.md §3.3, §4.2;
// docs/canvas-format.md §25.7): the places of the blocks its scene shows, by their stamps, and the pictures of their
// sprites, by the artwork's. It asks the kernel for what is missing, says what a block shows meanwhile, and lets go of
// what is no longer shown. Answers are applied in a frame (`frame`), as the model's other answers are.

import {
  cellRows,
  CELLS_WIDTH,
  decodePlaces,
  decodeSheet,
  MAX_HELD,
  MAX_SHEET_BYTES,
  MAX_STAMPS,
  MAX_STEP,
  PLACE_BYTES,
  sheetBytes,
  type BlockPlaces,
  type SpriteSheet,
} from './particles';
import type { PreviewValue } from './colourPreview';
import { MAX_SCOPE_BYTES } from './scopes';
import type { Scene } from './scene';
import type { ParticlesDraw, ParticlesShown, SceneDraw } from './sceneDraws';

/** A colour being chosen in the colour editor, with its value before the release (§25.6). */
export interface HeldColour {
  colour: string;
  value: { rgba: string } | { stops: { position: number; rgba: string }[] };
}

export interface ParticleHost {
  canvasParticles?(request: {
    viewId: string;
    stamps: readonly string[];
    opening: bigint;
    generation: bigint;
  }): Promise<ArrayBuffer>;
  canvasSprites?(request: {
    viewId: string;
    sprites: string;
    step: number;
    mostBytes: number;
    held?: readonly HeldColour[];
    opening: bigint;
    generation: bigint;
  }): Promise<ArrayBuffer>;
}

/** Where they are drawn from. */
export interface ParticleSink {
  setPlaces(stamp: string, places: BlockPlaces | null): void;
  /** Whether the device has room for it. */
  setSheet(sprites: string, sheet: SpriteSheet | null): boolean | Promise<boolean>;
}

/** The first pictures of an artwork take at most this much, so that something right is there at once. */
export const FIRST_BYTES = 4 * 1024 * 1024;
/** Texels a device pixel at the largest place: what is asked for, and below which the final renderer draws instead. */
export const DENSITY = { sharp: { wanted: 2, least: 0.5 }, soft: { wanted: 0.5, least: 0.125 } } as const;
/** Pictures that are not shown go after this long, in milliseconds. */
export const KEEP_MS = 10_000;
/** A block that a job simulates is asked for again after this long, in milliseconds. */
export const POLL_MS = 50;
/** The pictures in a colour that was let go stay this long, in milliseconds: what its release changed has an artwork of
 *  its own by then, and the colour of before does not flash between the two. */
export const LET_GO_MS = 250;
/** Requests for pictures under way at once. */
const MAX_ASKED = 4;

/** Why the view cannot draw the particles: more places than it may hold, or their pictures. */
export type ParticlesOver = 'places' | 'sprites';

interface Held {
  places: BlockPlaces;
  /** The longest way a unit of a sprite goes, in camera output pixels, among the places in the frame. */
  longest: number;
  /** The sheet whose cells said which of them reach into it. */
  by: SpriteSize | null;
}

type SpriteSize = Pick<SpriteSheet, 'step' | 'scale' | 'soft' | 'own' | 'bytes' | 'cells'>;

interface Sheet {
  of: SpriteSize;
  /** The kernel lowered it below the step asked for, to fit `most` bytes. */
  lowered: boolean;
  /** The bytes it was asked with. */
  most: number;
  /** The colours being chosen that it was drawn in (`hold`). */
  held: string;
  shownAt: number;
}

/** A scene's particle draws, and what its answers are asked with. */
interface Of {
  scene: Scene;
  draws: ParticlesDraw[];
  generation: bigint;
}

interface Ask {
  step: number;
  mostBytes: number;
  held: string;
}

type Arrived =
  | { kind: 'places'; stamps: readonly string[]; bytes: ArrayBuffer }
  | { kind: 'sheet'; sprites: string; ask: Ask; bytes: ArrayBuffer }
  | { kind: 'refused'; stamps: readonly string[]; sprites: string | null; error: unknown }
  | { kind: 'noRoom'; sprites: string };

/** The particle draws of a tree, the copies and the masks among them. */
export function particlesOf(draws: readonly SceneDraw[] | null | undefined): ParticlesDraw[] {
  const out: ParticlesDraw[] = [];
  const walk = (list: readonly SceneDraw[]) => {
    for (const d of list) {
      if (d.kind === 'particles') out.push(d);
      else if (d.kind === 'clip') {
        walk(d.mask);
        walk(d.draws);
      } else if (d.kind !== 'entry' && d.kind !== 'stand') walk(d.draws);
    }
  };
  walk(draws ?? []);
  return out;
}

/** The longest way a unit of a sprite goes among the places that reach into a frame of `size`; without `cells`, among
 *  those whose origin lies in it. */
export function longestOf(
  places: BlockPlaces,
  [width, height]: readonly [number, number],
  sheet: Pick<SpriteSheet, 'cells' | 'scale'> | null,
): number {
  const v = new DataView(places.bytes.buffer, places.bytes.byteOffset, places.bytes.byteLength);
  const f = (at: number) => v.getFloat32(at, true);
  let longest = 0;
  /** Of any place: without the pictures, one whose origin lies outside may reach in. */
  let any = 0;
  for (let i = 0; i < places.count; i++) {
    const at = i * PLACE_BYTES;
    if (v.getUint16(at + 30, true) === 0) continue;
    const [a, b, c, d, x, y] = [f(at), f(at + 4), f(at + 8), f(at + 12), f(at + 16), f(at + 20)];
    const q = (a * a + b * b + c * c + d * d) / 2;
    const det = a * d - b * c;
    const long = Math.sqrt(q + Math.sqrt(Math.max(q * q - det * det, 0)));
    if (!(long > longest)) continue;
    any = Math.max(any, long);
    let reach = 0;
    if (sheet) {
      const o = v.getUint16(at + 28, true) * 8;
      const [w, h, ox, oy] = [2, 3, 4, 5].map((k) => sheet.cells[o + k] ?? 0) as [
        number,
        number,
        number,
        number,
      ];
      const [l, t] = [sheet.cells[o] ?? 0, sheet.cells[o + 1] ?? 0];
      if (w === 0) continue;
      reach = (long * Math.hypot(Math.max(ox - l, l + w - ox), Math.max(oy - t, t + h - oy))) / sheet.scale;
    }
    if (x + reach >= 0 && x - reach <= width && y + reach >= 0 && y - reach <= height) longest = long;
  }
  return longest === 0 && !sheet ? any : longest;
}

/** The step at which a unit that goes `longest` device pixels has `wanted` texels for each of them, or a little more. */
export function stepFor(longest: number, wanted: number): number {
  const step = Math.ceil(2 * Math.log2(wanted * longest) - 1e-6);
  return Math.min(MAX_STEP, Math.max(-MAX_STEP, step));
}

/** Two draws of one block that may stand in for each other: the same artwork, through the same shadows, in the same
 *  frame (G-58 condition 2). */
const standsFor = (d: ParticlesDraw, frame: readonly number[]) =>
  JSON.stringify([d.effectId, d.blockId, d.sprites, d.copy.map((c) => c.effectId), frame]);

const shownBy = ({ stamp, sprites, through }: ParticlesDraw): ParticlesShown => ({ stamp, sprites, through });

const text = (e: unknown): string =>
  typeof e === 'string' ? e : e instanceof Error ? e.message : JSON.stringify(e);
const codeIn = (e: unknown, code: string) => text(e).includes(code);

export class ParticleStore {
  private readonly places = new Map<string, Held>();
  private readonly sheets = new Map<string, Sheet>();
  /** Why the final renderer refuses a block, by stamp. */
  private readonly refusals = new Map<string, string>();
  /** Blocks whose frame is far away: when the kernel last said so, and whether the person cancelled the job. `again`: a
   *  newer answer needs them too, so they are asked for once more. */
  private readonly far = new Map<string, { at: number; cancelled: boolean; again: boolean }>();
  /** Asked for and not given, until the next scene answer. */
  private readonly notNow = new Set<string>();
  /** Pictures the device or the kernel could not give: from which step on, or null when no smaller ones are tried. */
  private readonly noSheet = new Map<string, number | null>();
  /** Of those, the ones not taken because they did not fit the room: the part each artwork had then. When its part grows
   *  past that, the entry goes and its pictures are asked again (ruling G-68 item 1). */
  private readonly roomless = new Map<string, number>();
  /** The last places of a block that were there, by `standsFor`. */
  private readonly last = new Map<string, ParticlesShown>();
  private asked: Of | null = null;
  private readonly askedSheets = new Map<string, Ask>();
  private arrived: Arrived[] = [];
  /** The newest scene: what is asked for. */
  private wanted: Of | null = null;
  private shown: Of | null = null;
  private tooMany = false;
  /** Requests of before `leave` are dropped when they arrive. */
  private turn = 0;
  /** Device pixels a camera output pixel. */
  private device = 1;
  /** The bytes the pictures may take: what the scopes' targets leave of the view's bound (`trim`). */
  private room = MAX_SCOPE_BYTES;
  /** The colours being chosen, and as text; since when. */
  private held: { colours: readonly HeldColour[]; as: string; since: number } = {
    colours: [],
    as: '',
    since: 0,
  };

  constructor(
    private readonly viewId: string,
    private readonly host: ParticleHost,
    private readonly sink: ParticleSink,
    private readonly now: () => number,
    private readonly fail: (what: string, error: unknown) => void,
    /** What the view shows is no longer the kernel's: the scene is to be asked again. */
    private readonly stale: () => void,
  ) {}

  /** Requests under way. */
  get inFlight(): number {
    return (this.asked ? 1 : 0) + this.askedSheets.size;
  }

  /** A scene answer arrived: its places are asked for at once. */
  want(scene: Scene, generation: bigint): void {
    this.wanted = { scene, draws: particlesOf(scene.draws), generation };
    this.notNow.clear();
    for (const f of this.far.values()) f.again = true;
    this.pump();
  }

  /** The colours being chosen now: the pictures of the scene's own drawings are shown in them, the newest only. */
  hold(values: ReadonlyMap<string, PreviewValue>): void {
    const colours = heldColours(values);
    const as = colours.length > 0 ? JSON.stringify(colours) : '';
    if (as === this.held.as) return;
    this.held = { colours, as, since: this.now() };
    this.pump();
  }

  /** Whether each block of `scene` has what it shows, or will not have it. */
  ready(scene: Scene): boolean {
    return this.drawsOf(scene).every((d) => this.own(d) || this.hopeless(d));
  }

  /** `scene` is the view's: each block shows its own places, or the last ones that may stand in for them. */
  show(scene: Scene, generation: bigint): void {
    this.shown = { scene, draws: this.drawsOf(scene), generation };
    this.assign(true);
  }

  private assign(anew: boolean): void {
    const { scene, draws } = this.shown ?? { scene: null, draws: [] };
    const frame = frameOf(scene);
    const now = this.now();
    for (const d of draws) {
      const waited = d.drawn !== undefined;
      delete d.drawn;
      const key = standsFor(d, frame);
      if (this.own(d)) {
        if (anew || waited || !this.last.has(key)) this.last.set(key, shownBy(d));
      } else {
        const last = this.last.get(key);
        if (last && !this.refusals.has(d.stamp) && this.places.has(last.stamp)) d.drawn = last;
      }
      const sheet = this.sheets.get(d.sprites);
      if (sheet) sheet.shownAt = now;
    }
    this.sweep();
    this.pump();
  }

  /** Applies what has arrived, at least one answer and then within `budgetMs`. What the shown scene draws changed when
   *  true. */
  frame(device: number, budgetMs: number): boolean {
    this.device = device;
    const start = this.now();
    let changed = false;
    for (let n = 0; this.arrived.length > 0; n++) {
      if (n > 0 && this.now() - start >= budgetMs) break;
      const item = this.arrived.shift();
      if (item && this.apply(item)) changed = true;
    }
    if (changed) this.assign(false);
    else {
      for (const d of this.shown?.draws ?? []) {
        const sheet = this.sheets.get(d.sprites);
        if (sheet) sheet.shownAt = start;
      }
      this.pump();
    }
    for (const [key, s] of this.sheets) if (start - s.shownAt > KEEP_MS) this.dropSheet(key);
    return changed;
  }

  /** Whether nothing that `scene` shows is still to come, the finest pictures among it. */
  settled(scene: Scene): boolean {
    return (
      this.arrived.length === 0 &&
      this.drawsOf(scene).every(
        (d) =>
          this.hopeless(d) ||
          (this.own(d) &&
            !this.askedSheets.has(d.sprites) &&
            !this.askOf(d.sprites) &&
            !this.recoloured(d.sprites)),
      )
    );
  }

  /** Why the view cannot draw `scene`'s particles itself. */
  over(scene: Scene): ParticlesOver | null {
    if (this.tooMany) return 'places';
    for (const d of this.drawsOf(scene)) {
      if (this.barred(d.sprites) && this.noSheet.get(d.sprites) !== null) return 'sprites';
      const long = this.longest(d.sprites) * this.device;
      if (long === 0) continue;
      const s = this.sheets.get(d.sprites);
      if (!s) {
        if (this.capOf(d.sprites) < 1) return 'sprites';
        continue;
      }
      if (!this.full(s, this.capOf(d.sprites))) continue;
      if (s.of.scale / long < DENSITY[s.of.soft ? 'soft' : 'sharp'].least) return 'sprites';
    }
    return null;
  }

  /** What a person is told of the blocks of the shown scene that are not shown as they are at its frame; null: nothing is
   *  missing. It is made from the scene each time, so it never outlives its cause (ruling G-58 condition 2). */
  notice(): string | null {
    const { scene, draws } = this.shown ?? { scene: null, draws: [] };
    const frame = `frame ${String(scene?.frame ?? '')}`;
    const of = (d: ParticlesDraw): [rank: number, text: string] | null => {
      const why = this.refusals.get(d.stamp);
      if (why !== undefined) return [0, why];
      if (this.own(d)) return null;
      const far = this.far.get(d.stamp);
      if (far?.cancelled) return [1, `${frame} is not simulated (cancelled)`];
      if (this.barred(d.sprites)) return [2, 'their pictures could not be loaded'];
      if (this.notNow.has(d.stamp)) return [2, `${frame} could not be loaded`];
      return this.places.has(d.stamp)
        ? [4, 'their pictures are being drawn']
        : [3, `${frame} is being simulated`];
    };
    const [first] = draws.flatMap((d) => [of(d)].filter((x) => x !== null)).sort((a, b) => a[0] - b[0]);
    return first ? `Particles: ${first[1]}` : null;
  }

  /** The shown scene has particles. */
  get shows(): boolean {
    return (this.shown?.draws.length ?? 0) > 0;
  }

  /** It has pictures. */
  get keeps(): boolean {
    return this.sheets.size > 0;
  }

  /** The bytes of the pictures that are shown now, as the device holds them: their cells too (ruling G-63 item 2). */
  shownBytes(): number {
    const keys = new Set((this.shown?.draws ?? []).map((d) => d.sprites));
    let n = 0;
    for (const key of keys) {
      const s = this.sheets.get(key);
      if (s) n += sheetBytes(s.of);
    }
    return n;
  }

  /** The pictures may take `most` bytes from now on, what the scopes' targets leave of the view's one bound (design
   *  note 7 §4.2; ruling G-67 item 2). It lets go of those that are not shown, the least recently shown first, then of
   *  shown ones larger than their part, the largest first, until all take at most that; then of any, the largest first:
   *  the bound holds at all times, and what was let go of is asked for again at its part. */
  trim(most: number): void {
    this.room = Math.max(0, Math.floor(most));
    if (!this.makeRoom(0, null)) {
      const all = [...this.sheets].sort((a, b) => sheetBytes(b[1].of) - sheetBytes(a[1].of));
      let sum = this.keptBytes(null);
      for (const [key, s] of all) {
        if (sum <= this.room) break;
        sum -= sheetBytes(s.of);
        this.dropSheet(key);
      }
    }
  }

  /** The artworks the shown and the wanted scene have something to show of. */
  private showing(): Set<string> {
    const keys = new Set<string>();
    for (const of of [this.shown, this.wanted])
      for (const d of of?.draws ?? [])
        if (this.noSheet.get(d.sprites) !== null && this.measured(d, of?.scene ?? null) > 0)
          keys.add(d.sprites);
    return keys;
  }

  /** The part of the room each artwork shown has: the same for all, so that what is kept does not depend on the order
   *  in which the pictures arrive (ruling G-67 item 2). */
  private share(): number {
    return Math.floor(this.room / Math.max(1, this.showing().size));
  }

  /** The most bytes of pixels an artwork's pictures are asked with: its part less its cells' texture, and at most the
   *  kernel's bound. */
  private capOf(sprites: string): number {
    const s = this.sheets.get(sprites);
    const cells = s ? CELLS_WIDTH * 16 * cellRows(s.of.cells) : CELLS_WIDTH * 16;
    return Math.min(MAX_SHEET_BYTES, this.share() - cells);
  }

  /** No finer pictures of it can be had within `cap`: the kernel lowered them at that many bytes or more, or the next
   *  step, which takes about twice as much, does not fit it. */
  private full(s: Sheet, cap: number): boolean {
    return s.lowered && (s.most >= cap || cap < 2 * s.of.bytes);
  }

  private keptBytes(except: string | null): number {
    let sum = 0;
    for (const [key, s] of this.sheets) if (key !== except) sum += sheetBytes(s.of);
    return sum;
  }

  /** Lets go of pictures until `need` more bytes than the others of `key` fit the room: those not shown, the least
   *  recently shown first, then shown ones larger than their part, the largest first. Whether they fit. */
  private makeRoom(need: number, key: string | null): boolean {
    let sum = need + this.keptBytes(key);
    if (sum <= this.room) return true;
    const shown = this.showing();
    const share = this.share();
    const others = [...this.sheets].filter(([k]) => k !== key);
    const idle = others.filter(([k]) => !shown.has(k)).sort((a, b) => a[1].shownAt - b[1].shownAt);
    const large = others
      .filter(([k, s]) => shown.has(k) && sheetBytes(s.of) > share)
      .sort((a, b) => sheetBytes(b[1].of) - sheetBytes(a[1].of));
    for (const [k, s] of [...idle, ...large]) {
      if (sum <= this.room) break;
      sum -= sheetBytes(s.of);
      this.dropSheet(k);
    }
    return sum <= this.room;
  }

  /** Another project or engine: nothing held is of it. */
  leave(): void {
    this.turn++;
    for (const stamp of this.places.keys()) this.sink.setPlaces(stamp, null);
    for (const key of this.sheets.keys()) void this.sink.setSheet(key, null);
    this.places.clear();
    this.sheets.clear();
    this.refusals.clear();
    this.far.clear();
    this.notNow.clear();
    this.noSheet.clear();
    this.roomless.clear();
    this.last.clear();
    this.askedSheets.clear();
    this.asked = null;
    this.arrived = [];
    this.wanted = null;
    this.shown = null;
    this.tooMany = false;
  }

  private drawsOf(scene: Scene): ParticlesDraw[] {
    // An answer that changed the selection alone keeps the tree it had.
    for (const of of [this.shown, this.wanted]) if (of && of.scene.draws === scene.draws) return of.draws;
    return particlesOf(scene.draws);
  }

  /** Whether an artwork's pictures could not be had, at the size they are needed. */
  private barred(sprites: string): boolean {
    const from = this.noSheet.get(sprites);
    if (from === undefined || from === null) return from === null;
    return stepFor(this.longest(sprites) * this.device, DENSITY.sharp.wanted) > from - 2;
  }

  /** A block's own places are here, with pictures when there is something to show. */
  private own(d: ParticlesDraw): boolean {
    const p = this.places.get(d.stamp);
    return p !== undefined && (p.longest === 0 || this.sheets.has(d.sprites));
  }

  /** Nothing more comes for it before the next answer. */
  private hopeless(d: ParticlesDraw): boolean {
    return (
      this.tooMany ||
      this.refusals.has(d.stamp) ||
      this.far.has(d.stamp) ||
      this.notNow.has(d.stamp) ||
      this.barred(d.sprites) ||
      !this.host.canvasParticles ||
      !this.host.canvasSprites
    );
  }

  private longest(sprites: string): number {
    let n = 0;
    for (const of of [this.shown, this.wanted])
      for (const d of of?.draws ?? [])
        if (d.sprites === sprites) n = Math.max(n, this.measured(d, of?.scene ?? null));
    return n;
  }

  /** A block's longest, again when the pictures now say how far its sprites reach. */
  private measured(d: ParticlesDraw, scene: Scene | null): number {
    const p = this.places.get(d.stamp);
    if (!p || !scene) return 0;
    const by = this.sheets.get(d.sprites)?.of ?? null;
    if (p.by !== by) {
      p.longest = longestOf(p.places, frameOf(scene), by);
      p.by = by;
    }
    return p.longest;
  }

  /** Its pictures are not in the colours that are being chosen now. */
  private recoloured(sprites: string): boolean {
    const s = this.sheets.get(sprites);
    return s !== undefined && s.of.own && s.held !== this.held.as;
  }

  /** What is to be asked for an artwork now; null: what is here serves. */
  private askOf(sprites: string): Ask | null {
    const long = this.longest(sprites) * this.device;
    if (long === 0 || this.barred(sprites)) return null;
    // Asked within its part of the room only, so that what comes can be kept (ruling G-67 item 2).
    const cap = this.capOf(sprites);
    if (cap < 1) return null;
    const s = this.sheets.get(sprites);
    const held = this.held.as;
    if (!s) return { step: stepFor(long, DENSITY.sharp.wanted), mostBytes: Math.min(FIRST_BYTES, cap), held };
    const step = stepFor(long, DENSITY[s.of.soft ? 'soft' : 'sharp'].wanted);
    const finer = step > s.of.step && !this.full(s, cap);
    const coarser = step <= s.of.step - 2 && s.of.bytes > FIRST_BYTES;
    const other = this.recoloured(sprites) && (held !== '' || this.now() - this.held.since >= LET_GO_MS);
    const large = sheetBytes(s.of) > this.share();
    return finer || coarser || other || large ? { step, mostBytes: cap, held } : null;
  }

  private pump(): void {
    const { host, wanted: of } = this;
    if (!of || !host.canvasParticles || !host.canvasSprites) return;
    // A picture not taken for the room is asked again once its part has grown past the part it had then.
    if (this.roomless.size > 0) {
      const share = this.share();
      for (const [sprites, part] of this.roomless)
        if (share > part) {
          this.roomless.delete(sprites);
          this.noSheet.delete(sprites);
        }
    }
    const { generation } = of;
    const opening = of.scene.opening ?? 0n;
    const turn = this.turn;
    const all = [...new Set(of.draws.map((d) => d.stamp))];
    const missing = all.filter((s) => !this.places.has(s) && !this.refusals.has(s));
    const now = this.now();
    const due = (s: string) => {
      const far = this.far.get(s);
      return !far || far.again || (!far.cancelled && now - far.at >= POLL_MS);
    };
    // A request names all that is missing: the kernel ends what it simulates for a view that no longer asks for it.
    const open = missing.filter((s) => !this.notNow.has(s));
    const stamps = open.some(due) ? open : [];
    // A view past the bound stays so until it has the places of a scene within it.
    if (all.length > MAX_STAMPS) this.tooMany = true;
    else if (missing.length === 0) this.tooMany = false;
    if (stamps.length > 0 && all.length <= MAX_STAMPS && !this.asked) {
      this.asked = of;
      void host.canvasParticles({ viewId: this.viewId, stamps, opening, generation }).then(
        (bytes) => {
          this.take(turn, { kind: 'places', stamps, bytes });
        },
        (error: unknown) => {
          this.take(turn, { kind: 'refused', stamps, sprites: null, error });
        },
      );
    }
    for (const sprites of new Set(of.draws.map((d) => d.sprites))) {
      if (this.askedSheets.size >= MAX_ASKED) return;
      if (this.askedSheets.has(sprites)) continue;
      const ask = this.askOf(sprites);
      if (!ask) continue;
      this.askedSheets.set(sprites, ask);
      const { step, mostBytes } = ask;
      const held = this.held.colours.length > 0 ? { held: this.held.colours } : {};
      void host
        .canvasSprites({ viewId: this.viewId, sprites, step, mostBytes, ...held, opening, generation })
        .then(
          (bytes) => {
            this.take(turn, { kind: 'sheet', sprites, ask, bytes });
          },
          (error: unknown) => {
            this.take(turn, { kind: 'refused', stamps: [], sprites, error });
          },
        );
    }
  }

  private take(turn: number, item: Arrived): void {
    if (turn === this.turn) this.arrived.push(item);
  }

  private apply(item: Arrived): boolean {
    switch (item.kind) {
      case 'places': {
        const of = this.asked;
        this.asked = null;
        try {
          return this.placed(item, of);
        } catch (e) {
          for (const s of item.stamps) this.notNow.add(s);
          this.fail('particles', e);
          return true;
        }
      }
      case 'sheet':
        this.askedSheets.delete(item.sprites);
        try {
          this.pictured(item);
        } catch (e) {
          this.noSheet.set(item.sprites, null);
          this.roomless.delete(item.sprites);
          this.fail('sprites', e);
        }
        return true;
      case 'noRoom': {
        const step = this.sheets.get(item.sprites)?.of.step;
        if (step === undefined) return false;
        this.dropSheet(item.sprites);
        this.noSheet.set(item.sprites, step);
        this.roomless.delete(item.sprites);
        return true;
      }
      case 'refused':
        this.denied(item);
        return true;
    }
  }

  private denied({ stamps, sprites, error }: Extract<Arrived, { kind: 'refused' }>): void {
    const large = codeIn(error, 'limit.exceeded');
    const stale = codeIn(error, 'canvas.stale');
    const draws = this.wanted?.draws ?? [];
    if (sprites === null) {
      this.asked = null;
      // What a newer scene no longer shows is no loss.
      const missed = draws.some((d) => stamps.includes(d.stamp));
      for (const s of stamps) this.notNow.add(s);
      if (large && missed) this.tooMany = true;
      else if (stale && missed) this.stale();
      else if (!large && !stale) this.fail('particles', error);
      return;
    }
    const ask = this.askedSheets.get(sprites);
    this.askedSheets.delete(sprites);
    if (stale) {
      if (draws.some((d) => d.sprites === sprites)) this.stale();
    } else {
      this.noSheet.set(sprites, large ? (ask?.step ?? 0) : null);
      this.roomless.delete(sprites);
      if (!large) this.fail('sprites', error);
    }
  }

  /** Whether there is something new to show. */
  private placed(item: { stamps: readonly string[]; bytes: ArrayBuffer }, of: Of | null): boolean {
    const { blocks, refused, pending, cancelled } = decodePlaces(item.bytes);
    for (const s of item.stamps) this.far.delete(s);
    const at = this.now();
    for (const s of pending.keys()) this.far.set(s, { at, cancelled: false, again: false });
    for (const s of cancelled) this.far.set(s, { at, cancelled: true, again: false });
    const frame = frameOf(of?.scene ?? null);
    for (const [stamp, places] of blocks) {
      this.places.set(stamp, { places, longest: longestOf(places, frame, null), by: null });
      this.sink.setPlaces(stamp, places);
    }
    for (const [stamp, why] of refused) this.refusals.set(stamp, why);
    // An answer without one of its stamps is no answer for it.
    for (const s of item.stamps)
      if (!blocks.has(s) && !refused.has(s) && !this.far.has(s)) this.notNow.add(s);
    // The newest that stand in, also when a newer scene has come since.
    for (const d of of?.draws ?? [])
      if (blocks.has(d.stamp) && this.own(d)) this.last.set(standsFor(d, frame), shownBy(d));
    return blocks.size > 0 || refused.size > 0;
  }

  private pictured(item: { sprites: string; ask: Ask; bytes: ArrayBuffer }): void {
    const s = decodeSheet(item.bytes);
    if (s.stamp !== item.sprites) throw new TypeError('TTSP: another artwork');
    const { step, scale, soft, own, bytes, cells } = s;
    // Taken only when it fits beside what is kept: what is not shown goes first, then what is larger than its part
    // (ruling G-67 item 2).
    if (!this.makeRoom(sheetBytes(s), item.sprites)) {
      this.dropSheet(item.sprites);
      this.noSheet.set(item.sprites, step);
      this.roomless.set(item.sprites, this.share());
      return;
    }
    this.sheets.set(item.sprites, {
      of: { step, scale, soft, own, bytes, cells },
      held: item.ask.held,
      lowered: step < item.ask.step,
      most: item.ask.mostBytes,
      shownAt: this.now(),
    });
    this.noSheet.delete(item.sprites);
    this.roomless.delete(item.sprites);
    const turn = this.turn;
    const room = (fits: boolean) => {
      if (!fits) this.take(turn, { kind: 'noRoom', sprites: item.sprites });
    };
    const has = this.sink.setSheet(item.sprites, s);
    if (typeof has === 'boolean') room(has);
    else void has.then(room, () => undefined);
  }

  private dropSheet(key: string): void {
    if (this.sheets.delete(key)) void this.sink.setSheet(key, null);
  }

  /** Keeps the places of the two scenes and of what stands in for them. */
  private sweep(): void {
    const keep = new Set<string>();
    const blocks = new Set<string>();
    for (const of of [this.shown, this.wanted])
      for (const d of of?.draws ?? []) {
        keep.add(d.stamp);
        if (d.drawn) keep.add(d.drawn.stamp);
        blocks.add(standsFor(d, frameOf(of?.scene ?? null)));
      }
    for (const [key, last] of this.last) {
      if (blocks.has(key)) keep.add(last.stamp);
      else this.last.delete(key);
    }
    for (const stamp of this.places.keys())
      if (!keep.has(stamp)) {
        this.places.delete(stamp);
        this.sink.setPlaces(stamp, null);
      }
    for (const stamp of this.refusals.keys()) if (!keep.has(stamp)) this.refusals.delete(stamp);
    for (const stamp of this.far.keys()) if (!keep.has(stamp)) this.far.delete(stamp);
  }
}

/** The colours being chosen as a request takes them, in the order of their ids; none past the kernel's bound. */
function heldColours(values: ReadonlyMap<string, PreviewValue>): HeldColour[] {
  const hex = (c: readonly number[]) => `#${c.map((n) => n.toString(16).padStart(2, '0')).join('')}`;
  return [...values]
    .sort(([a], [b]) => (a < b ? -1 : 1))
    .slice(0, MAX_HELD)
    .map(([colour, v]) => ({
      colour,
      value:
        'solid' in v
          ? { rgba: hex(v.solid) }
          : { stops: v.stops.map(([position, c]) => ({ position, rgba: hex(c) })) },
    }));
}

/** The camera's output size. */
const frameOf = (scene: Scene | null): [number, number] => {
  const size = scene?.camera?.size;
  return size ? [size[0], size[1]] : [0, 0];
};
