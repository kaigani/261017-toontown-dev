// Ruling F-40 step 2 (design note 4 §8.2): a Top or Side view's overlay built incrementally. Each item the answer draws
// (an element edge-on, a camera, a ghost, a pivot path, a path with its motion points, one node's ticks, an arm, the
// furniture) is keyed by what it is and hashed by what it draws; an item whose hash is unchanged keeps its triangles,
// so an answer that changes one node (a commit, an undo) tessellates that node only. Form 1.5 (canvas format §14.3; M6
// C6.1c step (a)): the still part is built from the answer's plane-unit parts as anchored triangles, drawn through its
// mapping by the GPU, so a pan or a zoom within the thinning bucket keeps every still triangle; the moving part stays
// in view pixels. Through the mapping the parts equal `stagingTris`'s output, in its order. (Off the page's thread is the other form F-40 allows: workers are refused
// by ADR-0001 until the IPC boundary covers worker builds, ticket M1 C1.2; the handoff asks.)
import {
  AnchorPen,
  AnchorTris,
  IDENTITY,
  unitLinear,
  ViewPen,
  ViewTris,
  type Affine,
  type Pen,
} from './geometry';
import type { Scene } from './scene';
import {
  drawArm,
  drawCamera,
  drawFurniture,
  drawGhost,
  drawPath,
  drawPathCurrent,
  drawPivotPath,
  drawSegment,
  drawTicks,
  tickGroups,
  type StagingDrawn,
} from './sceneOverlay';
import type { PlaneParts, StagingFurniture } from './sceneStaging';

export interface OrthoBuilt {
  /** The still part, anchored in the view plane's units (form 1.5, canvas format §14.3): drawn through `planeToView`,
   *  so a pan or a zoom within the thinning bucket keeps it (the same object: nothing rebuilt or uploaded). */
  readonly still: AnchorTris;
  readonly planeToView: Affine;
  /** The moving part (the selected elements edge-on, the arms, the furniture) in view pixels: a drag's preview moves
   *  it by its own transform (F-40 step 3). */
  readonly moving: ViewTris;
  readonly shown: StagingDrawn['shown'];
}

/** A running 32-bit hash of numbers (by their bits) and strings. */
class Hash {
  private static readonly f = new Float64Array(1);
  private static readonly u = new Uint32Array(Hash.f.buffer);
  h = 0x811c9dc5;
  n(x: number): this {
    Hash.f[0] = x;
    this.h = Math.imul(this.h ^ (Hash.u[0] ?? 0), 16777619);
    this.h = Math.imul(this.h ^ (Hash.u[1] ?? 0), 16777619);
    return this;
  }
  p(q: readonly [number, number]): this {
    return this.n(q[0]).n(q[1]);
  }
  ps(list: readonly (readonly [number, number])[]): this {
    this.n(list.length);
    for (const q of list) this.p(q);
    return this;
  }
  b(v: boolean): this {
    return this.n(v ? 1 : 0);
  }
  s(v: string): this {
    for (let i = 0; i < v.length; i++) this.h = Math.imul(this.h ^ v.charCodeAt(i), 16777619);
    return this;
  }
}

interface Kept<T> {
  readonly hash: number;
  readonly tris: T;
}

export class OrthoOverlayBuilder {
  private still = new Map<string, Kept<AnchorTris>>();
  private moving = new Map<string, Kept<ViewTris>>();
  /** The directions the anchored items' offsets were taken at (the view type and the mapping's unit linear part). */
  private directions = '';
  private joinedStill: { order: number; tris: AnchorTris } | null = null;
  private joinedMoving: { order: number; tris: ViewTris } | null = null;
  /** The content hashes of the last build's stamped parts (form 1.4, §13): a part whose stamp is unchanged has the same
   *  content, so its hash is taken again rather than computed over every point (measured: hashing the kept paths'
   *  points was most of a navigation answer's build). A path's by its stamp; the segments' by theirs, in order. */
  private pathHashes = new Map<string, number>();
  private segmentHashes: { stamp: string; hashes: number[] } | null = null;
  /** Items tessellated by the last build (the test's measure of what an answer re-drew). */
  rebuilt = 0;

  /** Builds the overlay of `scene` and calls `done` with it (synchronously). */
  build(scene: Scene, split: boolean, done: (built: OrthoBuilt) => void): void {
    done(this.buildNow(scene, split));
  }

  /** The overlay of a Top or Side answer, the unchanged items' triangles reused. */
  buildNow(scene: Scene, split: boolean): OrthoBuilt {
    // The plane-unit parts (form 1.5) are anchored through the answer's mapping; an answer without them (view pixels)
    // is its own plane, drawn through the identity.
    const mapped = scene.plane && scene.ortho ? scene.ortho.planeToView : null;
    const planeToView: Affine = mapped ?? IDENTITY;
    const plane: PlaneParts = scene.plane ?? {
      segments: scene.segments ?? [],
      cameras: scene.cameras ?? [],
      staging: scene.staging ?? null,
    };
    const dir = unitLinear(planeToView);
    // A new rotation (or view type) changes the offsets' directions: every item is drawn again (§14.3).
    const directions = `${scene.viewType}:${dir.map((x) => x.toFixed(9)).join(',')}`;
    if (directions !== this.directions) {
      this.directions = directions;
      this.still = new Map();
      this.moving = new Map();
      this.joinedStill = null;
      this.joinedMoving = null;
    }
    const nextStill = new Map<string, Kept<AnchorTris>>();
    const nextMoving = new Map<string, Kept<ViewTris>>();
    this.rebuilt = 0;
    const stillParts: AnchorTris[] = [];
    const movingParts: ViewTris[] = [];
    // The order of the items and their hashes: unchanged, the joined part of the last build is reused as it is.
    const stillOrder = new Hash();
    const movingOrder = new Hash();
    const shown = {
      segments: 0,
      cameras: 0,
      paths: 0,
      markers: 0,
      ghosts: 0,
      arms: 0,
      handles: 0,
      circle: false,
    };
    /** An item of the still part, hashed by its plane-unit content. */
    const still = (key: string, hash: number, draw: (pen: Pen) => void): void => {
      const old = this.still.get(key);
      let tris: AnchorTris;
      if (old?.hash === hash) {
        tris = old.tris;
      } else {
        tris = new AnchorTris(128);
        draw(new AnchorPen(tris, dir));
        this.rebuilt++;
      }
      nextStill.set(key, { hash, tris });
      stillParts.push(tris);
      stillOrder.s(key).n(hash);
    };
    /** An item of the moving part, hashed by its view-pixel content. */
    const moving = (key: string, hash: number, draw: (pen: Pen) => void): void => {
      const old = this.moving.get(key);
      let tris: ViewTris;
      if (old?.hash === hash) {
        tris = old.tris;
      } else {
        tris = new ViewTris(96);
        draw(new ViewPen(tris));
        this.rebuilt++;
      }
      nextMoving.set(key, { hash, tris });
      movingParts.push(tris);
      movingOrder.s(key).n(hash);
    };
    const orthogonal = scene.viewType === 'top' || scene.viewType === 'side';
    if (orthogonal) {
      const view = scene.segments ?? [];
      const stamp = scene.plane ? (scene.segmentsStamp ?? null) : null;
      const known = stamp !== null && this.segmentHashes?.stamp === stamp ? this.segmentHashes.hashes : null;
      const hashes: number[] = [];
      plane.segments.forEach((s, i) => {
        const v = view[i];
        const h = known?.[i] ?? segmentHash(s);
        hashes.push(h);
        if (s.selected && split && v) {
          moving(`s:${s.elementId}`, segmentHash(v), (x) => {
            drawSegment(x, v);
          });
        } else {
          still(`s:${s.elementId}`, h, (x) => {
            drawSegment(x, s);
          });
        }
        shown.segments++;
      });
      this.segmentHashes = stamp !== null ? { stamp, hashes } : null;
      for (const c of plane.cameras) {
        const h = new Hash().p(c.position).ps(c.wedge).ps(c.handles).b(c.selected).b(c.current).h;
        still(`c:${c.elementId}`, h, (x) => {
          drawCamera(x, c);
        });
        shown.cameras++;
      }
    }
    const st = plane.staging;
    // The moving part is drawn from the view-pixel parts (the same items, mapped once at parse).
    const vst = scene.staging ?? null;
    if (st) {
      for (const g of st.ghosts) {
        still(`g:${g.elementId}/${g.pegId}`, new Hash().ps(g.points).h, (x) => {
          drawGhost(x, g);
        });
        shown.ghosts++;
      }
      for (const p of st.pivotPaths) {
        still(`v:${p.nodeId}`, new Hash().ps(p.points).h, (x) => {
          drawPivotPath(x, p);
        });
      }
      const pathHashes = new Map<string, number>();
      for (const p of st.paths) {
        let h = scene.plane && p.stamp ? this.pathHashes.get(p.stamp) : undefined;
        if (h === undefined) {
          const hash = new Hash().ps(p.points);
          for (const m of p.motionPoints) hash.s(m.kind).p(m.at);
          h = hash.h;
        }
        if (p.stamp) pathHashes.set(p.stamp, h);
        still(`p:${p.nodeId}`, h, (x) => {
          drawPath(x, p);
        });
        // The node at the current frame, its own item: playback moves it alone.
        still(`pc:${p.nodeId}`, p.current ? new Hash().p(p.current).h : 0, (x) => {
          drawPathCurrent(x, p);
        });
        shown.paths++;
      }
      this.pathHashes = pathHashes;
      for (const [node, list] of tickGroups(st)) {
        const hash = new Hash();
        for (const m of list) hash.n(m.frame).p(m.at);
        still(`t:${node}`, hash.h, (x) => {
          drawTicks(x, list);
        });
        shown.markers += list.length;
      }
      // The arms are furniture (F-53 item 3): in the moving part when split, as `stagingTris` draws them.
      st.arms.forEach((a, i) => {
        const va = vst?.arms[i];
        if (split && va) {
          moving(`a:${a.pegId}`, new Hash().p(va.from).ps(va.to).h, (x) => {
            drawArm(x, va);
          });
        } else {
          still(`a:${a.pegId}`, new Hash().p(a.from).ps(a.to).h, (x) => {
            drawArm(x, a);
          });
        }
        shown.arms++;
      });
      const f = split ? (vst?.furniture ?? null) : inViewOrder(st.furniture, planeToView);
      if (f) {
        const hash = new Hash().s(f.tool).n(f.box[0]).n(f.box[1]).n(f.box[2]).n(f.box[3]);
        for (const hd of f.handles) hash.s(hd.kind).n(hd.index).p(hd.at);
        if (f.pivot) hash.p(f.pivot);
        if (f.circle) hash.p(f.circle.centre).n(f.circle.radius);
        (split ? moving : still)('f:', hash.h, (x) => {
          drawFurniture(x, f);
        });
        // What `drawFurniture` counts: every handle, and the circle when there is one.
        shown.handles += f.handles.length;
        shown.circle = f.circle !== null;
      }
    }
    this.still = nextStill;
    this.moving = nextMoving;
    const so = stillOrder.n(stillParts.length).h;
    const mo = movingOrder.n(movingParts.length).h;
    if (this.joinedStill?.order !== so) this.joinedStill = { order: so, tris: joinedAnchored(stillParts) };
    if (this.joinedMoving?.order !== mo) this.joinedMoving = { order: mo, tris: joined(movingParts) };
    return { still: this.joinedStill.tris, planeToView, moving: this.joinedMoving.tris, shown };
  }
}

/** The furniture with its box's ends in the order the view's box has them (the smaller view coordinate first): its
 *  corners are then drawn in the same order through a flipping mapping. */
function inViewOrder(f: StagingFurniture | null, m: Affine): StagingFurniture | null {
  if (!f) return null;
  const [x0, y0, x1, y1] = f.box;
  const box: StagingFurniture['box'] = [
    m[0] < 0 ? x1 : x0,
    m[3] < 0 ? y1 : y0,
    m[0] < 0 ? x0 : x1,
    m[3] < 0 ? y0 : y1,
  ];
  return { ...f, box };
}

function segmentHash(s: PlaneParts['segments'][number]): number {
  return new Hash().s(s.elementId).ps(s.outline).b(s.selected).b(s.locked).b(s.current).h;
}

/** The anchored parts as one set of triangles, in order (one copy). */
function joinedAnchored(parts: readonly AnchorTris[]): AnchorTris {
  let n = 0;
  for (const p of parts) n += p.data.length;
  const out = new Float64Array(n);
  let at = 0;
  for (const p of parts) {
    out.set(p.data, at);
    at += p.data.length;
  }
  return AnchorTris.wrap(out);
}

/** The parts as one set of triangles, in order (one copy). */
function joined(parts: readonly ViewTris[]): ViewTris {
  let n = 0;
  for (const p of parts) n += p.data.length;
  const out = new Float64Array(n);
  let at = 0;
  for (const p of parts) {
    out.set(p.data, at);
    at += p.data.length;
  }
  return ViewTris.wrap(out);
}
