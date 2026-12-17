// The canvas back-end contract (M4 C4.2b; ADR-0007 decision 3: WebGPU and WebGL2 ship with the same features; design
// note 2 §3). A back end holds resident drawings (it is the model's `ResidentSink`), draws one frame through
// `drawFrame`'s layer order, and reports what it holds.

import type { HeldPreview } from './carried';
import type { PreviewMap } from './envelope';
import type { HeldFill, TexturePixels } from './fillPaint';
import type { Affine, AnchorTris, ViewTris } from './geometry';
import type { ResidentSink } from './model';
import type { EffectPicture, ScopeVerdict } from './effectFallback';
import type { BlockPlaces, SpriteSheet } from './particles';
import type { Scene } from './scene';
import type { SceneDraw } from './sceneDraws';

export type BackendKind = 'webgpu' | 'webgl2';

export interface FrameInput {
  scene: Scene | null;
  /** Drawing → view pixels (the announced `drawingToView`): the Drawing view's entries. */
  drawingToView: Affine;
  /** Camera view: camera output pixels → view pixels (the answer's `cameraToView`); each entry is drawn through it
   *  composed with its own `matrix` (camera-view note §6). Null in the Drawing view. */
  cameraToView: Affine | null;
  /** The live transform preview (preview note 8): the Camera-view occurrences of these elements are drawn through
   *  `transform · cameraToView · matrix`, and what they carry by its own way (`heldWay`). Null when no drag is
   *  previewing. */
  preview: HeldPreview | null;
  /** The Select preview (preview note §3) and Perspective's (design note 4 §6): the entry of `drawingId` is drawn as its
   *  two resident parts, `rest` through the entry's mapping and `selection` through `transform` after it (view pixels)
   *  and `map` before it (drawing units, the vertex stage's envelope), when both are resident. */
  split: {
    drawingId: string;
    rest: string;
    selection: string;
    transform: Affine;
    map?: PreviewMap | null;
  } | null;
  /** Reposition All's preview (design note 4 §6): the entry of `drawingId` drawn through `map` (drawing units) before
   *  its own mapping. */
  moved: { drawingId: string; map: PreviewMap } | null;
  /** The view's size in CSS pixels (= view pixels). */
  width: number;
  height: number;
  /** Device pixels per view pixel. */
  dpr: number;
  /** The static layers changed since the last frame (or the view did): redraw them; else reuse them (06 §6.9). */
  staticDirty: boolean;
  /** The grid's triangles in view pixels (built by `gridGeometry`), under or over the drawings. */
  grid: ViewTris | null;
  /** Layer 9's triangles in view pixels. */
  overlay: ViewTris | null;
  /** The overlay's smoothing (ruling F-45 item 4): multisampled when true. A scene view gives its answer's
   *  `display.smoothPaths`; absent, the `display.smoothToolOverlays` preference decides, as before. */
  overlaySmooth?: boolean;
  /** A scene view's moving part (ruling F-40 step 3; design note 4 §8.3): the selection's furniture and, in Top and
   *  Side, the selected elements edge-on, drawn over the overlay through `transform` (a drag's preview, the identity
   *  otherwise) into a target of their own, smoothed by `smooth` (the answer's `display.antialiasToolOverlays`). The
   *  triangles are uploaded only when they change: a drag's frame moves them by the transform alone. */
  moving?: { tris: ViewTris; transform: Affine; smooth: boolean } | null;
  /** A Top or Side view's still overlay (form 1.5, canvas format §14.3): anchored triangles drawn as `planeToView ×
   *  anchor + offset` under `overlay`, in its target. Uploaded only when the triangles change: a pan or a zoom redraws
   *  them through the new mapping alone. */
  anchored?: { tris: AnchorTris; planeToView: Affine } | null;
  /** A scene view's gesture feedback (a drag's own line), drawn last over everything and uploaded every frame: small,
   *  kept apart so the overlay's cached triangles are not joined with it at every drag frame (F-40 step 3). */
  gesture?: ViewTris | null;
  /** A drawing tool's ink on a drawing that stands under effects (M7 design note 5 §7.5), in view pixels: drawn over that
   *  drawing wherever the tree has it, through the same effects, with the static layers. Null when it is layer 9's. */
  held?: ViewTris | null;
  /** What is drawn of the scene's effects (M7 design note 5 §7.4): absent, the kernel's tree; `plain`, the scene without
   *  them; `picture`, the final renderer's picture (`setEffectPicture`), made when camera output pixels lay in device
   *  pixels as `made` says. */
  effects?: { mode: 'plain' } | { mode: 'picture'; made: Affine };
}

export interface BackendStats {
  kind: BackendKind;
  /** Bytes of geometry and slot data held on the GPU (the resident account of design note 1 §5). */
  residentBytes: number;
  residentDrawings: number;
  /** Drawings drawn in the last redraw of the static layers. */
  drawn: number;
  /** Frames whose static layers were redrawn / reused (overlay buffering, 06 §6.9). */
  staticRedraws: number;
  staticReuses: number;
  /** The back end's last error report (a GL error code, a device error), or null. */
  lastError: string | null;
}

export interface Renderer extends ResidentSink {
  readonly kind: BackendKind;
  /** A particle block's places by their stamp (docs/canvas-format.md §25.3); `null` drops them. */
  setPlaces(stamp: string, places: BlockPlaces | null): void;
  /** The pictures of an artwork's sprites (§25.6); `null` drops them. A block is drawn when both are there. Whether the
   *  device has room for them. */
  setSheet(sprites: string, sheet: SpriteSheet | null): boolean | Promise<boolean>;
  /** Bytes of the images the scopes hold now. */
  scopeBytes(): number;
  /** Solid colour values from the scene (06 §6.3): slots of these ids take the new value without geometry. */
  setColours(colours: Record<string, [number, number, number, number]>): void;
  /** The colour editor's gradient previews (M7 design note 3 §4.2): colour id → stops (position, RGBA), drawn in
   *  place of the stops of that colour's gradient records; an empty map draws every record's own. */
  setGradientStops(
    stops: ReadonlyMap<string, readonly (readonly [number, [number, number, number, number]])[]>,
  ): void;
  /** The longest side of an image the device takes, in pixels. */
  readonly maxImageSide: number;
  /** A texture image's pixels (§23), drawn by the texture meshes that name it; `null` drops them. Without pixels a
   *  texture mesh draws its slot's mean colour. */
  setImage(id: string, image: TexturePixels | null): void;
  /** `display.smoothBitmaps` (06 §6.6; live): textures sampled between their pixels' centres, or at the nearest. */
  setSmoothImages(on: boolean): void;
  /** The Edit Texture tool's drag (M7 design note 3 §6.1): its object's fill drawn through the held mapping, until
   *  `null`. */
  setHeldFill(held: HeldFill | null): void;
  /** The canvas is drawn without a graphics device, by the context's own report when it was made. */
  readonly software: boolean;
  /** Whether the images the scopes of `draws` need in this view fit `most` bytes and the device; makes them when they
   *  do (M7 design note 5 §7.4). */
  scopesFit(
    draws: readonly SceneDraw[] | null,
    cameraToView: Affine | null,
    width: number,
    height: number,
    most: number,
  ): ScopeVerdict;
  /** The final renderer's picture of the view, drawn while a frame's `effects` asks for it; `null` drops it. */
  setEffectPicture(p: EffectPicture | null): void;
  /** Draws one frame. */
  frame(input: FrameInput): void;
  /** `display.antiAliasing` (01 §7.2, 06 §6.9; live): multisampled drawing layers on or off. */
  setAntialias(on: boolean): void;
  /** `display.smoothToolOverlays` (01 §7.2, 06 §6.9; live): the tool overlay multisampled or not. */
  setSmoothOverlays(on: boolean): void;
  /** Resolves when the GPU has finished the frames submitted so far (the back-end measurement, SI-136). */
  finish(): Promise<void>;
  stats(): BackendStats;
  destroy(): void;
}

/** A back end that cannot start: the error text starts with "webgpu unavailable" or "webgl2 unavailable" (the canvas
 *  rule set's step 0 keys on these). */
export class BackendUnavailable extends Error {
  constructor(kind: BackendKind, why: string) {
    super(`${kind} unavailable: ${why}`);
    this.name = 'BackendUnavailable';
  }
}
