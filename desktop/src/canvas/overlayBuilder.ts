// Ruling F-40 step 2 (design note 4 §8.2): a Top or Side view's overlay built incrementally. Each item the answer draws
// (an element edge-on, a camera, a ghost, a pivot path, a path with its motion points, one node's ticks, an arm, the
// furniture) is keyed by what it is and hashed by what it draws; an item whose hash is unchanged keeps its triangles,
// so an answer that changes one node (a commit, an undo) tessellates that node only. The parts are joined in
// `stagingTris`'s order and equal its output. (Off the page's thread is the other form F-40 allows: workers are refused
// by ADR-0001 until the IPC boundary covers worker builds, ticket M1 C1.2; the handoff asks.)
import { apply, ViewTris } from './geometry';
import type { Scene } from './scene';
import {
  stagingTris,
  drawArm,
  drawCamera,
  drawFurniture,
  drawGhost,
  drawPath,
  drawPathCurrent,
  drawPivotPath,
  drawSegment,
  drawTicks,
  overlayToView,
  tickGroups,
  type StagingDrawn,
} from './sceneOverlay';
import type { Pt } from './selection';

export interface OrthoBuilt {
  readonly still: ViewTris;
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

interface Kept {
  readonly hash: number;
  readonly tris: ViewTris;
}

/** The mapping an answer's view-pixel points depend on: a navigation step changes it and moves every item. */
function mappingOf(scene: Scene): string {
  const o = (scene as { ortho?: { planeToView?: readonly number[] } | null }).ortho;
  return `${scene.viewType}:${o?.planeToView ? o.planeToView.join(',') : ''}`;
}

export class OrthoOverlayBuilder {
  private kept = new Map<string, Kept>();
  private mapping = '';
  /** Items tessellated by the last build (the test's measure of what an answer re-drew). */
  rebuilt = 0;

  /** Builds the overlay of `scene` and calls `done` with it (synchronously). */
  build(scene: Scene, split: boolean, done: (built: OrthoBuilt) => void): void {
    done(this.buildNow(scene, split));
  }

  /** The overlay of a Top or Side answer, the unchanged items' triangles reused. */
  buildNow(scene: Scene, split: boolean): OrthoBuilt {
    // A navigation step (a new mapping) moves every item: drawn at once into one buffer, and the cache starts again
    // (measured: keying and joining every item cost more than the direct build when nothing can be reused).
    const mapping = mappingOf(scene);
    if (mapping !== this.mapping) {
      this.mapping = mapping;
      this.kept = new Map();
      const st = stagingTris(scene, true, split);
      this.rebuilt = -1;
      return { still: st.tris, moving: st.moving, shown: st.shown };
    }
    const next = new Map<string, Kept>();
    this.rebuilt = 0;
    const still: ViewTris[] = [];
    const moving: ViewTris[] = [];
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
    const item = (key: string, hash: number, draw: (t: ViewTris) => void): ViewTris => {
      const old = this.kept.get(key);
      let tris: ViewTris;
      if (old?.hash === hash) {
        tris = old.tris;
      } else {
        tris = new ViewTris(96);
        draw(tris);
        this.rebuilt++;
      }
      next.set(key, { hash, tris });
      return tris;
    };
    const orthogonal = scene.viewType === 'top' || scene.viewType === 'side';
    if (orthogonal) {
      for (const s of scene.segments ?? []) {
        const h = new Hash().s(s.elementId).ps(s.outline).b(s.selected).b(s.locked).b(s.current).h;
        const t = item(`s:${s.elementId}`, h, (x) => {
          drawSegment(x, s);
        });
        (s.selected && split ? moving : still).push(t);
        shown.segments++;
      }
      for (const c of scene.cameras ?? []) {
        const h = new Hash().p(c.position).ps(c.wedge).ps(c.handles).b(c.selected).b(c.current).h;
        still.push(
          item(`c:${c.elementId}`, h, (x) => {
            drawCamera(x, c);
          }),
        );
        shown.cameras++;
      }
    }
    const st = scene.staging;
    if (st) {
      const v = overlayToView(scene);
      const vh = new Hash().n(v[0]).n(v[1]).n(v[2]).n(v[3]).n(v[4]).n(v[5]).h;
      const map = (p: readonly [number, number]): Pt => apply(v, p[0], p[1]);
      for (const g of st.ghosts) {
        const h = new Hash().n(vh).ps(g.points).h;
        still.push(
          item(`g:${g.elementId}/${g.pegId}`, h, (x) => {
            drawGhost(x, g, map);
          }),
        );
        shown.ghosts++;
      }
      for (const p of st.pivotPaths) {
        const h = new Hash().n(vh).ps(p.points).h;
        still.push(
          item(`v:${p.nodeId}`, h, (x) => {
            drawPivotPath(x, p, map);
          }),
        );
      }
      for (const p of st.paths) {
        const hash = new Hash().n(vh).ps(p.points);
        for (const m of p.motionPoints) hash.s(m.kind).p(m.at);
        still.push(
          item(`p:${p.nodeId}`, hash.h, (x) => {
            drawPath(x, p, map);
          }),
        );
        // The node at the current frame, its own item: playback moves it alone.
        const ch = p.current ? new Hash().n(vh).p(p.current).h : 0;
        still.push(
          item(`pc:${p.nodeId}`, ch, (x) => {
            drawPathCurrent(x, p, map);
          }),
        );
        shown.paths++;
      }
      for (const [node, list] of tickGroups(st, map)) {
        const hash = new Hash();
        for (const m of list) hash.n(m.frame).p(m.at);
        still.push(
          item(`t:${node}`, hash.h, (x) => {
            drawTicks(x, list);
          }),
        );
        shown.markers += list.length;
      }
      // The arms are furniture (F-53 item 3): in the moving part when split, as `stagingTris` draws them.
      for (const a of st.arms) {
        const h = new Hash().n(vh).p(a.from).ps(a.to).h;
        (split ? moving : still).push(
          item(`a:${a.pegId}`, h, (x) => {
            drawArm(x, a, map);
          }),
        );
        shown.arms++;
      }
      const f = st.furniture;
      if (f) {
        const hash = new Hash().s(f.tool).n(f.box[0]).n(f.box[1]).n(f.box[2]).n(f.box[3]);
        for (const hd of f.handles) hash.s(hd.kind).n(hd.index).p(hd.at);
        if (f.pivot) hash.p(f.pivot);
        if (f.circle) hash.p(f.circle.centre).n(f.circle.radius);
        const t = item('f:', hash.h, (x) => {
          drawFurniture(x, f);
        });
        // What `drawFurniture` counts: every handle, and the circle when there is one.
        shown.handles += f.handles.length;
        shown.circle = f.circle !== null;
        (split ? moving : still).push(t);
      }
    }
    this.kept = next;
    return { still: joined(still), moving: joined(moving), shown };
  }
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
