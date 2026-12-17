// The WebGL2 back end (M4 C4.2b; ADR-0007 decisions 3 and 5: the mandatory path, also the software path on WARP or
// SwiftShader; design note 2 §1, §3). Same features as `webgpu.ts`:
// - drawing meshes uploaded as decoded (12-byte interleaved vertices), colours from a per-drawing slot texture so a
//   solid colour change needs no geometry (06 §6.3), gradients evaluated per fragment;
// - a drawing below full opacity, or shaded, is drawn to an offscreen target and composited, so overlaps inside it do
//   not darken (SI-139);
// - layers 1 to 8 render to a cached scene target reused while only the overlay changes (06 §6.9 overlay buffering);
// - MSAA when `interactiveAntialiasing` is on (06 §6.9).

import { copyInView, drawFrame, entryParts, type LayerOps } from './layers';
import { DRAWING_PREFIX, VERTEX_LEN, type DecodedDrawing, type Rgba as FormatRgba } from './format';
import {
  packPreviews as packPreviewsOf,
  NO_STOPS,
  packStops,
  recordColour,
  showStops,
  slotValueOf,
  type PackedStops,
} from './gradientStops';
import { showHeld, type HeldFill, type MappedMesh } from './fillPaint';
import { IDENTITY, type Affine, type AnchorTris, type ViewTris } from './geometry';
import { BackendUnavailable, type BackendStats, type FrameInput, type Renderer } from './renderer';
import { type SceneEntry } from './scene';
import type { DrawColour, SceneDraw } from './sceneDraws';
import { keepImages, MAX_SCOPE_BYTES, planScopes, ScopeStack, type Region, type ScopesPlan } from './scopes';
import { heldMove, packParticles, packSky, PARTICLE_FLOATS, shownOf } from './particleDraw';
import { createGlParticles } from './webgl2Particles';
import { createGlPicture, deviceToPicture } from './webgl2Picture';
import { createGlScopes, FX_GLSL, unitColour, type ScopeImage } from './webgl2Scopes';

const MESH_VS = `#version 300 es
layout(location = 0) in vec2 a_pos;
layout(location = 1) in uint a_slot;
// Where the vertex is drawn (design note 13 §4): a skin's deformed position, else a_pos itself (the same buffer).
layout(location = 2) in vec2 a_def;
uniform mat3 u_d2c;
// A gradient's unit map reads the rest point (1: a TTRD mesh, or a skin's deformable fill) or the deformed one (0: a
// skin's rigid fill, TTSK 1.1's bit; 03 §7.5).
uniform int u_gradRest;
uniform sampler2D u_slots;
uniform int u_mapKind;
uniform vec4 u_map[3];
// The preview's envelope in drawing units (design note 4 §6; envelope.ts packMap): 1 projective, 2 bilinear.
vec2 mapPos(vec2 p) {
  if (u_mapKind == 1) {
    float w = u_map[1].z * p.x + u_map[1].w * p.y + 1.0;
    // The kernel's signed denominator guard (Envelope::apply; finding C44B-R1S-06): no division by zero at the pole.
    if (abs(w) < 1e-12) w = w < 0.0 ? -1e-12 : 1e-12;
    return vec2((u_map[0].x * p.x + u_map[0].y * p.y + u_map[0].z) / w,
                (u_map[0].w * p.x + u_map[1].x * p.y + u_map[1].y) / w);
  }
  if (u_mapKind == 2) {
    float u = (p.x - u_map[0].x) * u_map[0].z;
    float v = (p.y - u_map[0].y) * u_map[0].w;
    return u_map[1].xy + u * u_map[1].zw + v * u_map[2].xy + u * v * u_map[2].zw;
  }
  return p;
}
flat out vec4 v_col;
out vec2 v_dpos;
void main() {
  vec3 c = u_d2c * vec3(mapPos(a_def), 1.0);
  gl_Position = vec4(c.xy, 0.0, 1.0);
  v_col = texelFetch(u_slots, ivec2(int(a_slot), 0), 0);
  v_dpos = u_gradRest == 1 ? a_pos : a_def;
}`;

const MESH_FS = `#version 300 es
precision highp float;
flat in vec4 v_col;
in vec2 v_dpos;
uniform int u_mode;
uniform mat3 u_d2u;
uniform int u_stopCount;
uniform float u_stopPos[16];
uniform vec4 u_stopCol[16];
uniform vec4 u_tint;
uniform sampler2D u_img;
uniform int u_tile;
// A colour transform of effects (06 §3.2): on the straight colour, before the display's own tint and opacity.
uniform int u_fx;
uniform vec4 u_mult;
uniform vec4 u_add;
out vec4 o;
${FX_GLSL}
// Between two stops, each weighted by its alpha, as the final renderer blends them (SI-271).
vec4 between(vec4 a, vec4 b, float t) {
  float alpha = mix(a.a, b.a, t);
  return alpha > 0.0 ? vec4(mix(a.rgb * a.a, b.rgb * b.a, t) / alpha, alpha) : mix(a, b, t);
}
vec4 gradient(float t) {
  t = clamp(t, 0.0, 1.0);
  vec4 c = u_stopCol[0];
  if (t <= u_stopPos[0]) return c;
  for (int i = 1; i < 16; i++) {
    if (i >= u_stopCount) break;
    float p0 = u_stopPos[i - 1];
    float p1 = u_stopPos[i];
    if (t <= p1) return between(u_stopCol[i - 1], u_stopCol[i], clamp((t - p0) / max(p1 - p0, 1e-6), 0.0, 1.0));
    c = u_stopCol[i];
  }
  return c;
}
// A texture (design note 3 §6.1): premultiplied pixels; with tiling off the unit square alone, its edges covered over a
// pixel.
vec4 image(vec2 q) {
  vec4 t = textureLod(u_img, q, 0.0);
  if (u_fx == 1 && t.a > 0.0) {
    vec4 s = fx(vec4(min(t.rgb / t.a, vec3(1.0)), t.a), u_mult, u_add);
    t = vec4(s.rgb * s.a, s.a);
  }
  if (u_tile == 1) return t;
  vec2 w = max(vec2(length(vec2(dFdx(q.x), dFdy(q.x))), length(vec2(dFdx(q.y), dFdy(q.y)))), vec2(1e-9));
  vec2 c = clamp(q / w + 0.5, 0.0, 1.0) * clamp((1.0 - q) / w + 0.5, 0.0, 1.0);
  return t * c.x * c.y;
}
void main() {
  vec4 c = v_col;
  if (u_mode == 3) {
    vec4 t = image((u_d2u * vec3(v_dpos, 1.0)).xy);
    o = u_tint.a > 0.0 ? vec4(u_tint.rgb * t.a, t.a) : t;
    return;
  }
  if (u_mode != 0) {
    vec2 u = (u_d2u * vec3(v_dpos, 1.0)).xy;
    c = gradient(u_mode == 1 ? u.x : length(u - vec2(0.5)) / 0.5);
  }
  if (u_fx == 1) {
    c = fx(c, u_mult, u_add);
    // A solid colour is a whole number again, as the renderer's is.
    if (u_mode == 0) c = floor(c * 255.0 + 0.5) / 255.0;
  }
  if (u_tint.a > 0.0) c.rgb = u_tint.rgb;
  o = vec4(c.rgb * c.a, c.a);
}`;

const VIEW_VS = `#version 300 es
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec4 a_col;
uniform vec2 u_size;
uniform mat3 u_m;
out vec4 v_col;
void main() {
  vec2 p = (u_m * vec3(a_pos, 1.0)).xy;
  gl_Position = vec4(p.x / u_size.x * 2.0 - 1.0, 1.0 - p.y / u_size.y * 2.0, 0.0, 1.0);
  v_col = a_col;
}`;

// The anchored overlay (form 1.5, canvas format §14.3): the anchor through the view's mapping, then its offset in view
// pixels.
const ANCHOR_VS = `#version 300 es
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec4 a_col;
layout(location = 2) in vec2 a_off;
uniform vec2 u_size;
uniform mat3 u_m;
out vec4 v_col;
void main() {
  vec2 p = (u_m * vec3(a_pos, 1.0)).xy + a_off;
  gl_Position = vec4(p.x / u_size.x * 2.0 - 1.0, 1.0 - p.y / u_size.y * 2.0, 0.0, 1.0);
  v_col = a_col;
}`;

const VIEW_FS = `#version 300 es
precision highp float;
in vec4 v_col;
out vec4 o;
// An effect's colour on ink held under it (M7 C7.2b); 0: none.
uniform int u_fx;
uniform vec4 u_mult;
uniform vec4 u_add;
${FX_GLSL}
void main() {
  vec4 c = u_fx == 1 ? floor(fx(v_col, u_mult, u_add) * 255.0 + 0.5) / 255.0 : v_col;
  o = vec4(c.rgb * c.a, c.a);
}`;

const COMP_VS = `#version 300 es
out vec2 v_uv;
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  v_uv = (p + 1.0) * 0.5;
  gl_Position = vec4(p, 0.0, 1.0);
}`;

const COMP_FS = `#version 300 es
precision highp float;
in vec2 v_uv;
uniform sampler2D u_tex;
uniform float u_alpha;
out vec4 o;
void main() { o = texture(u_tex, v_uv) * u_alpha; }`;

/** Redraws without a scope after which the scopes' images are dropped. */
export const KEEP_SCOPES = 120;

/** Shade's opacity (SI-139). */
export const SHADE_OPACITY = 0.4;

interface GpuMesh extends MappedMesh {
  vao: WebGLVertexArrayObject;
  buffers: WebGLBuffer[];
  count: number;
  mode: 0 | 1 | 2 | 3;
  /** A texture mesh's image (mode 3): drawn in its slot's mean colour until the image is here. */
  image: { id: string; tile: boolean } | null;
  stopPos: Float32Array;
  stopCol: Float32Array;
  stopCount: number;
  /** A gradient's colour (its first vertex's slot), else null; its own stops (the preview's when one applies). */
  colourId: string | null;
  own: PackedStops;
  /** 0 for a skin's rigid gradient (its unit map reads the deformed point), else 1. */
  gradRest: number;
  /** A skin's solid record or rigid gradient (design note 12 §10; ruling F-125): drawn once per sample, its union, by a
   *  stencil test, so a fold of a translucent paint does not darken. */
  once: boolean;
}

interface GpuDrawing {
  meshes: GpuMesh[];
  /** A skin's deformed vertices (12-byte stride, every record's in turn), written by `deform`; null for TTRD. */
  def: WebGLBuffer | null;
  slots: WebGLTexture;
  slotIds: string[];
  slotKinds: string[];
  slotValues: Uint8Array;
  /** The slot values as uploaded (a gradient slot's own first stop). */
  slotOwn: Uint8Array;
  /** The drawing's id (`dr_` + its ULID): its own colour entries are read first (§21). */
  drawingId: string;
  rev: bigint;
  bytes: number;
}

class Target {
  fb: WebGLFramebuffer;
  rb: WebGLRenderbuffer | null = null;
  /** The stencil of the framebuffer drawn into (a target that draws skins), and the last record number written. */
  private stencilRb: WebGLRenderbuffer | null = null;
  private ref = 255;
  resolveFb: WebGLFramebuffer;
  tex: WebGLTexture;
  w = 0;
  h = 0;
  private sized = 0;
  constructor(
    private readonly gl: WebGL2RenderingContext,
    public samples: number,
    private readonly stencil = false,
  ) {
    const fb = gl.createFramebuffer();
    const resolveFb = gl.createFramebuffer();
    const tex = gl.createTexture();
    this.fb = fb;
    this.resolveFb = resolveFb;
    this.tex = tex;
  }
  ensure(w: number, h: number) {
    if (w === this.w && h === this.h && this.sized === this.samples) return;
    this.sized = this.samples;
    const gl = this.gl;
    this.w = w;
    this.h = h;
    gl.bindTexture(gl.TEXTURE_2D, this.tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.resolveFb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.tex, 0);
    if (this.samples > 0) {
      if (this.rb) gl.deleteRenderbuffer(this.rb);
      this.rb = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, this.rb);
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, this.samples, gl.RGBA8, w, h);
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.fb);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, this.rb);
    }
    if (this.stencil) {
      // The stencil has the colour's sample count, on the framebuffer drawn into (F-125).
      if (this.stencilRb) gl.deleteRenderbuffer(this.stencilRb);
      this.stencilRb = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, this.stencilRb);
      if (this.samples > 0)
        gl.renderbufferStorageMultisample(gl.RENDERBUFFER, this.samples, gl.DEPTH24_STENCIL8, w, h);
      else gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH24_STENCIL8, w, h);
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.resolveFb);
      gl.framebufferRenderbuffer(
        gl.FRAMEBUFFER,
        gl.DEPTH_STENCIL_ATTACHMENT,
        gl.RENDERBUFFER,
        this.samples > 0 ? null : this.stencilRb,
      );
      if (this.samples > 0) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.fb);
        gl.framebufferRenderbuffer(
          gl.FRAMEBUFFER,
          gl.DEPTH_STENCIL_ATTACHMENT,
          gl.RENDERBUFFER,
          this.stencilRb,
        );
      }
      this.ref = 255;
    }
  }
  /**
   * The next record number (1-255) for a record drawn once per sample into this target, which is bound: the stencil
   * test "not equal r", operation "replace with r" (design note 12 §10). A number is never reused without a clear: the
   * stencil is cleared when the numbers wrap, so an earlier record's samples never stop a later one.
   */
  nextRef(): number {
    if (this.ref >= 255) {
      const gl = this.gl;
      gl.stencilMask(0xff);
      gl.clearStencil(0);
      gl.clear(gl.STENCIL_BUFFER_BIT);
      this.ref = 0;
    }
    this.ref++;
    return this.ref;
  }
  /** The framebuffer to draw into. */
  drawFb(): WebGLFramebuffer {
    return this.samples > 0 ? this.fb : this.resolveFb;
  }
  resolve() {
    if (this.samples === 0) return;
    const gl = this.gl;
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.fb);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.resolveFb);
    gl.blitFramebuffer(0, 0, this.w, this.h, 0, 0, this.w, this.h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
  }
  bytes(): number {
    return this.w * this.h * this.pixelBytes();
  }
  pixelBytes(): number {
    return 4 * (1 + this.samples + (this.stencil ? Math.max(1, this.samples) : 0));
  }
  sizedSamples(): number {
    return this.sized;
  }
  destroy() {
    const gl = this.gl;
    gl.deleteFramebuffer(this.fb);
    gl.deleteFramebuffer(this.resolveFb);
    gl.deleteTexture(this.tex);
    if (this.rb) gl.deleteRenderbuffer(this.rb);
    if (this.stencilRb) gl.deleteRenderbuffer(this.stencilRb);
  }
}

function program(gl: WebGL2RenderingContext, vs: string, fs: string): WebGLProgram {
  const shader = (type: number, src: string) => {
    const s = gl.createShader(type);
    if (!s) throw new Error('cannot create a shader');
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS))
      throw new Error(gl.getShaderInfoLog(s) ?? 'shader compile');
    return s;
  };
  const p = gl.createProgram();
  gl.attachShader(p, shader(gl.VERTEX_SHADER, vs));
  gl.attachShader(p, shader(gl.FRAGMENT_SHADER, fs));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? 'program link');
  return p;
}

/** Drawing → clip space for a view of `w` × `h` view pixels, as a column-major mat3. */
export function drawingToClip(d2v: Affine, w: number, h: number): Float32Array {
  const sx = 2 / w;
  const sy = -2 / h;
  const [a, b, c, d, e, f] = d2v;
  return new Float32Array([sx * a, sy * b, 0, sx * c, sy * d, 0, sx * e - 1, sy * f + 1, 1]);
}

const mat3 = (m: readonly number[]) =>
  new Float32Array([m[0] ?? 1, m[1] ?? 0, 0, m[2] ?? 0, m[3] ?? 1, 0, m[4] ?? 0, m[5] ?? 0, 1]);

export interface WebGL2Options {
  /** 06 §6.9 `interactiveAntialiasing` (default on): 4× MSAA. */
  antialias?: boolean;
}

/** Camera output pixels to the canvas's device pixels. */
export const toDevicePixels = (cameraToView: Affine | null, dx: number, dy: number): Affine => {
  const [a, b, c, d, e, f] = cameraToView ?? IDENTITY;
  return [a * dx, b * dy, c * dx, d * dy, e * dx, f * dy];
};

let software: boolean | null = null;
/** Whether this window's contexts draw without a graphics device: a context that must not is refused. */
function softwareGl(): boolean {
  if (software === null) {
    const probe = document
      .createElement('canvas')
      .getContext('webgl2', { failIfMajorPerformanceCaveat: true });
    software = probe === null;
    probe?.getExtension('WEBGL_lose_context')?.loseContext();
  }
  return software;
}

export function createWebGL2(canvas: HTMLCanvasElement, opts: WebGL2Options = {}): Renderer {
  const antialias = opts.antialias ?? true;
  const gl = canvas.getContext('webgl2', {
    antialias: false,
    premultipliedAlpha: true,
    alpha: false,
    preserveDrawingBuffer: true,
  });
  if (!gl) throw new BackendUnavailable('webgl2', 'no WebGL2 context');
  const maxSamples = Math.min(4, Number(gl.getParameter(gl.MAX_SAMPLES)) || 0);
  const samples = antialias ? maxSamples : 0;
  const meshProg = program(gl, MESH_VS, MESH_FS);
  const viewProg = program(gl, VIEW_VS, VIEW_FS);
  const compProg = program(gl, COMP_VS, COMP_FS);
  const u = (p: WebGLProgram, n: string) => gl.getUniformLocation(p, n);
  const mu = {
    d2c: u(meshProg, 'u_d2c'),
    slots: u(meshProg, 'u_slots'),
    mode: u(meshProg, 'u_mode'),
    d2u: u(meshProg, 'u_d2u'),
    stopCount: u(meshProg, 'u_stopCount'),
    stopPos: u(meshProg, 'u_stopPos'),
    stopCol: u(meshProg, 'u_stopCol'),
    tint: u(meshProg, 'u_tint'),
    mapKind: u(meshProg, 'u_mapKind'),
    map: u(meshProg, 'u_map'),
    gradRest: u(meshProg, 'u_gradRest'),
    img: u(meshProg, 'u_img'),
    tile: u(meshProg, 'u_tile'),
    fx: u(meshProg, 'u_fx'),
    mult: u(meshProg, 'u_mult'),
    add: u(meshProg, 'u_add'),
  };
  const vu = {
    size: u(viewProg, 'u_size'),
    m: u(viewProg, 'u_m'),
    fx: u(viewProg, 'u_fx'),
    mult: u(viewProg, 'u_mult'),
    add: u(viewProg, 'u_add'),
  };
  const anchorProg = program(gl, ANCHOR_VS, VIEW_FS);
  const au = { size: u(anchorProg, 'u_size'), m: u(anchorProg, 'u_m') };
  const cu = { tex: u(compProg, 'u_tex'), alpha: u(compProg, 'u_alpha') };
  // One vertex buffer per kind of view triangles (the grid and the overlay; the moving part, F-40 step 3), each
  // uploaded only when its triangles change.
  const viewBuffer = () => {
    const vao = gl.createVertexArray();
    const vbo = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 24, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 24, 8);
    gl.bindVertexArray(null);
    return { vao, vbo, uploaded: null as ViewTris | null };
  };
  const viewBuf = viewBuffer();
  const movingBuf = viewBuffer();
  const gestureBuf = viewBuffer();
  const heldBuf = viewBuffer();
  // The anchored overlay's buffer: x, y, ox, oy, r, g, b, a per vertex (32 bytes).
  const anchorBuf = (() => {
    const vao = gl.createVertexArray();
    const vbo = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 32, 0);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 2, gl.FLOAT, false, 32, 8);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 32, 16);
    gl.bindVertexArray(null);
    return { vao, vbo, uploaded: null as AnchorTris | null };
  })();
  const emptyVao = gl.createVertexArray();
  // The targets drawings are drawn into carry a stencil (a skin's records are drawn once per sample, F-125).
  const scene = new Target(gl, samples, true);
  const group = new Target(gl, samples, true);
  // The tool overlay's own target (display.smoothToolOverlays), composited over the static layers.
  const overlayTarget = new Target(gl, maxSamples);
  // The preference's samples for the overlay; a scene view's answer decides its own (F-45 item 4).
  let prefOverlaySamples = maxSamples;
  // The moving part's own target (F-40 step 3), redrawn when its triangles, transform, size or samples change.
  const movingTarget = new Target(gl, maxSamples);
  let movingDrawn: { tris: ViewTris; m: string; w: number; h: number; samples: number } | null = null;
  // The overlay last drawn into its target: an unchanged overlay (the same triangles, size and samples) is composited
  // from the target without being uploaded or drawn again (C42B-R2-01: a committed long stroke's ink stays on screen
  // until its reload is drawn, and re-uploading 10,000 segments every frame slowed exactly those frames).
  let overlayDrawn: {
    tris: ViewTris | null;
    anchored: AnchorTris | null;
    m: string;
    w: number;
    h: number;
    samples: number;
  } | null = null;
  const drawings = new Map<string, GpuDrawing>();
  let colours: Record<string, FormatRgba> = {};
  let gradients: ReadonlyMap<string, PackedStops> = new Map();
  const counters = { drawn: 0, staticRedraws: 0, staticReuses: 0 };
  let lastError: string | null = null;
  let errorReadAt = -Infinity;
  // A lost context is told by its event at once, not by the error read (which runs at most every 250 ms; F-78 item 4).
  // Nothing is restored: the canvas reports it (the summary's `lastError`) until the window starts again.
  canvas.addEventListener('webglcontextlost', () => {
    lastError = 'webgl2: context lost';
  });

  // The textures (design note 3 §6.1), on texture unit 1 with a sampler of their own: repeated or not, smooth or not.
  const maxImageSide = Number(gl.getParameter(gl.MAX_TEXTURE_SIZE)) || 2048;
  const images = new Map<string, { tex: WebGLTexture; bytes: number }>();
  let smoothImages = true;
  let held: HeldFill | null = null;
  const samplerOf = (tile: boolean, smooth: boolean) => {
    const s = gl.createSampler();
    const wrap = tile ? gl.REPEAT : gl.CLAMP_TO_EDGE;
    const filter = smooth ? gl.LINEAR : gl.NEAREST;
    gl.samplerParameteri(s, gl.TEXTURE_WRAP_S, wrap);
    gl.samplerParameteri(s, gl.TEXTURE_WRAP_T, wrap);
    gl.samplerParameteri(s, gl.TEXTURE_MIN_FILTER, filter);
    gl.samplerParameteri(s, gl.TEXTURE_MAG_FILTER, filter);
    return s;
  };
  const samplers = [
    [samplerOf(false, false), samplerOf(false, true)],
    [samplerOf(true, false), samplerOf(true, true)],
  ] as const;
  /** Binds `tex` and `sampler` where a texture mesh reads them, and leaves unit 0 active. */
  const bindImage = (tex: WebGLTexture, sampler: WebGLSampler) => {
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.bindSampler(1, sampler);
    gl.activeTexture(gl.TEXTURE0);
  };
  const pixels = (tex: WebGLTexture, w: number, h: number, rgba: Uint8Array) => {
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.activeTexture(gl.TEXTURE0);
  };
  // Unit 1 always holds a complete texture: the mesh program names it whether a mesh reads it or not.
  const noImage = gl.createTexture();
  pixels(noImage, 1, 1, new Uint8Array(4));

  const slotTexture = (d: GpuDrawing) => {
    gl.bindTexture(gl.TEXTURE_2D, d.slots);
    const n = Math.max(1, d.slotIds.length);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, n, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, d.slotValues);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  };
  const applyColours = (d: GpuDrawing) => {
    let changed = false;
    for (const [i, id] of d.slotIds.entries()) {
      const own = d.slotOwn.subarray(i * 4, i * 4 + 4);
      const c = slotValueOf(d.slotKinds[i], id, own, colours, gradients, d.drawingId);
      if (!c) continue;
      for (let k = 0; k < 4; k++) {
        if (d.slotValues[i * 4 + k] !== c[k]) {
          d.slotValues[i * 4 + k] = c[k] ?? 0;
          changed = true;
        }
      }
    }
    if (changed) slotTexture(d);
  };

  const meshOf = (
    vertices: Uint8Array,
    indices: Uint32Array,
    count: number,
    def: { buf: WebGLBuffer; offset: number } | null = null,
  ): Omit<
    GpuMesh,
    | 'mode'
    | 'd2u'
    | 'ownD2u'
    | 'tag'
    | 'image'
    | 'stopPos'
    | 'stopCol'
    | 'stopCount'
    | 'colourId'
    | 'own'
    | 'gradRest'
    | 'once'
  > => {
    const vao = gl.createVertexArray();
    const vbo = gl.createBuffer();
    const ibo = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, VERTEX_LEN, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribIPointer(1, 1, gl.UNSIGNED_SHORT, VERTEX_LEN, 8);
    // Where it is drawn: a skin's deformed vertices, else its own positions again.
    if (def) gl.bindBuffer(gl.ARRAY_BUFFER, def.buf);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 2, gl.FLOAT, false, VERTEX_LEN, def ? def.offset : 0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
    gl.bindVertexArray(null);
    return { vao, buffers: [vbo, ibo], count };
  };

  const drop = (id: string) => {
    const d = drawings.get(id);
    if (!d) return;
    for (const m of d.meshes) {
      gl.deleteVertexArray(m.vao);
      for (const b of m.buffers) gl.deleteBuffer(b);
    }
    gl.deleteTexture(d.slots);
    if (d.def) gl.deleteBuffer(d.def);
    drawings.delete(id);
  };

  const upload = (id: string, dd: DecodedDrawing) => {
    drop(id);
    const slots = gl.createTexture();
    const slotValues = new Uint8Array(Math.max(1, dd.slots.length) * 4);
    dd.slots.forEach((s, i) => {
      slotValues.set(s.rgba, i * 4);
    });
    const slotIds = dd.slots.map((s) => s.id);
    const meshes: GpuMesh[] = [];
    let bytes = slotValues.byteLength;
    const none = {
      mode: 0 as const,
      d2u: null,
      ownD2u: null,
      tag: 0,
      image: null,
      stopPos: NO_STOPS.pos,
      stopCol: NO_STOPS.col,
      stopCount: 0,
      colourId: null,
      own: NO_STOPS,
      gradRest: 1,
      once: false,
    };
    // A skin (design note 13 §4): one buffer of its deformed vertices, at rest until the first `deform`.
    const def = dd.skin ? gl.createBuffer() : null;
    const defAt: number[] = [];
    if (def && dd.skin) {
      const rest = new Uint8Array(dd.skin.vertexCount * VERTEX_LEN);
      let at = 0;
      for (const r of dd.records) {
        defAt.push(at);
        if (r.kind === 'bitmap') continue;
        rest.set(r.vertices, at);
        at += r.vertices.byteLength;
      }
      gl.bindBuffer(gl.ARRAY_BUFFER, def);
      gl.bufferData(gl.ARRAY_BUFFER, rest, gl.DYNAMIC_DRAW);
      bytes += rest.byteLength;
    }
    const defOf = (i: number) => (def ? { buf: def, offset: defAt[i] ?? 0 } : null);
    for (const [i, r] of dd.records.entries()) {
      if (r.kind === 'solid') {
        if (r.indices.length === 0) continue;
        meshes.push({
          ...meshOf(r.vertices, r.indices, r.indices.length, defOf(i)),
          ...none,
          once: def !== null,
        });
        bytes += r.vertices.byteLength + r.indices.byteLength;
      } else if (r.kind === 'gradient') {
        if (r.indices.length === 0) continue;
        const own = packStops(r.stops);
        meshes.push({
          ...meshOf(r.vertices, r.indices, r.indices.length, defOf(i)),
          mode: r.radial ? 2 : 1,
          d2u: r.drawingToUnit,
          ownD2u: r.drawingToUnit,
          tag: r.tag ?? 0,
          image: null,
          stopPos: own.pos,
          stopCol: own.col,
          stopCount: own.count,
          colourId: recordColour(r.vertices, slotIds),
          own,
          gradRest: dd.skin?.rigid[i] ? 0 : 1,
          once: dd.skin?.rigid[i] === true,
        });
        bytes += r.vertices.byteLength + r.indices.byteLength;
      } else if (r.kind === 'texture') {
        if (r.indices.length === 0) continue;
        meshes.push({
          ...meshOf(r.vertices, r.indices, r.indices.length, defOf(i)),
          ...none,
          mode: 3,
          d2u: r.drawingToUnit,
          ownD2u: r.drawingToUnit,
          tag: r.tag ?? 0,
          image: { id: r.imageId, tile: r.tile },
        });
        bytes += r.vertices.byteLength + r.indices.byteLength;
      } else {
        // A bitmap reference: its quad in the slot's mean colour until bitmap transport exists (SI-137).
        const v = new DataView(new ArrayBuffer(4 * VERTEX_LEN));
        for (let i = 0; i < 4; i++) {
          v.setFloat32(i * VERTEX_LEN, r.quad[i * 2] ?? 0, true);
          v.setFloat32(i * VERTEX_LEN + 4, r.quad[i * 2 + 1] ?? 0, true);
          v.setUint16(i * VERTEX_LEN + 8, r.slot, true);
        }
        meshes.push({ ...meshOf(new Uint8Array(v.buffer), new Uint32Array([0, 1, 2, 0, 2, 3]), 6), ...none });
        bytes += 4 * VERTEX_LEN + 24;
      }
    }
    const d: GpuDrawing = {
      meshes,
      def,
      slots,
      slotIds,
      slotKinds: dd.slots.map((s) => s.kind),
      slotValues,
      slotOwn: slotValues.slice(),
      drawingId: `${DRAWING_PREFIX}${dd.drawingUlid}`,
      rev: dd.rev,
      bytes,
    };
    for (const m of meshes) {
      showStops(m, gradients);
      showHeld(m, d.drawingId, d.rev, held);
    }
    slotTexture(d);
    applyColours(d);
    drawings.set(id, d);
  };

  const viewTris = (
    t: ViewTris | null,
    w: number,
    h: number,
    m: Affine = IDENTITY,
    buf = viewBuf,
    fx: DrawColour | null = null,
    /** The bound target, for ink that covers each sample once however its triangles overlap; null: no stencil. */
    once: Target | null = null,
  ) => {
    if (!t || t.vertexCount === 0) return;
    gl.useProgram(viewProg);
    gl.uniform1i(vu.fx, fx ? 1 : 0);
    if (fx) {
      const c = unitColour(fx);
      gl.uniform4fv(vu.mult, c.mult);
      gl.uniform4fv(vu.add, c.add);
    }
    gl.uniform2f(vu.size, w, h);
    gl.uniformMatrix3fv(vu.m, false, [m[0], m[1], 0, m[2], m[3], 0, m[4], m[5], 1]);
    gl.bindVertexArray(buf.vao);
    if (buf.uploaded !== t) {
      gl.bindBuffer(gl.ARRAY_BUFFER, buf.vbo);
      gl.bufferData(gl.ARRAY_BUFFER, t.float32, gl.STREAM_DRAW);
      buf.uploaded = t;
    }
    if (once) {
      gl.enable(gl.STENCIL_TEST);
      gl.stencilMask(0xff);
      gl.stencilFunc(gl.NOTEQUAL, once.nextRef(), 0xff);
      gl.stencilOp(gl.KEEP, gl.KEEP, gl.REPLACE);
    }
    gl.drawArrays(gl.TRIANGLES, 0, t.vertexCount);
    if (once) gl.disable(gl.STENCIL_TEST);
    gl.bindVertexArray(null);
  };

  const anchorTris = (t: AnchorTris, w: number, h: number, m: Affine) => {
    if (t.vertexCount === 0) return;
    gl.useProgram(anchorProg);
    gl.uniform2f(au.size, w, h);
    gl.uniformMatrix3fv(au.m, false, [m[0], m[1], 0, m[2], m[3], 0, m[4], m[5], 1]);
    gl.bindVertexArray(anchorBuf.vao);
    if (anchorBuf.uploaded !== t) {
      gl.bindBuffer(gl.ARRAY_BUFFER, anchorBuf.vbo);
      gl.bufferData(gl.ARRAY_BUFFER, t.float32, gl.STATIC_DRAW);
      anchorBuf.uploaded = t;
    }
    gl.drawArrays(gl.TRIANGLES, 0, t.vertexCount);
    gl.bindVertexArray(null);
  };

  const composite = (tex: WebGLTexture, alpha: number) => {
    gl.useProgram(compProg);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.uniform1i(cu.tex, 0);
    gl.uniform1f(cu.alpha, alpha);
    gl.bindVertexArray(emptyVao);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(null);
  };

  // The images of the scopes of a picture with effects (M7 C7.2b).
  let picture: [number, number] = [0, 0];
  const bindPicture = () => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, scene.drawFb());
    gl.viewport(0, 0, picture[0], picture[1]);
  };
  const scopes = createGlScopes(gl, (vs, fs) => program(gl, vs, fs), bindPicture);
  /** Redraws since the last picture with a scope: their images go after a while without one. */
  let plain = 0;
  /** The least need the device has refused: that much or more is not asked of it again. */
  let refusedBytes = Infinity;
  /** The bound `scopesFit` was asked with last: images that are kept stay under it. */
  let mostBytes = MAX_SCOPE_BYTES;
  /** What the scopes need, in the images that are there where they serve (one rule for the question and the frame). */
  const planFor = (draws: readonly SceneDraw[], toDevice: Affine, w: number, h: number): ScopesPlan =>
    keepImages(
      planScopes(draws, toDevice, w, h, group.pixelBytes()),
      scopes.held(),
      w,
      h,
      group.pixelBytes(),
      mostBytes,
    );
  let errorSeen: string | null = null;
  const swarm = createGlParticles(gl, (vs, fs) => program(gl, vs, fs));
  const uniforms = new Float32Array(PARTICLE_FLOATS);
  const still = createGlPicture(gl, (vs, fs) => program(gl, vs, fs));

  const noMap = new Float32Array(12);
  const drawMeshes = (
    d: GpuDrawing,
    d2c: Float32Array,
    tint: SceneEntry['tint'],
    mapKind = 0,
    map: Float32Array | null = null,
    /** The bound target, for a skin's records drawn once per sample (F-125); null: no stencil. */
    target: Target | null = null,
    /** An effect's colour transform. */
    fx: DrawColour | null = null,
  ) => {
    gl.useProgram(meshProg);
    gl.uniform1i(mu.fx, fx ? 1 : 0);
    if (fx) {
      const c = unitColour(fx);
      gl.uniform4fv(mu.mult, c.mult);
      gl.uniform4fv(mu.add, c.add);
    }
    gl.uniformMatrix3fv(mu.d2c, false, d2c);
    gl.uniform1i(mu.mapKind, mapKind);
    gl.uniform4fv(mu.map, map ?? noMap);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, d.slots);
    gl.uniform1i(mu.slots, 0);
    gl.uniform1i(mu.img, 1);
    gl.uniform4f(
      mu.tint,
      tint ? tint[0] / 255 : 0,
      tint ? tint[1] / 255 : 0,
      tint ? tint[2] / 255 : 0,
      tint ? 1 : 0,
    );
    const stencil = target !== null && d.meshes.some((m) => m.once);
    if (stencil) {
      gl.enable(gl.STENCIL_TEST);
      gl.stencilMask(0xff);
    }
    for (const m of d.meshes) {
      if (stencil) {
        if (m.once) {
          gl.stencilFunc(gl.NOTEQUAL, target.nextRef(), 0xff);
          gl.stencilOp(gl.KEEP, gl.KEEP, gl.REPLACE);
        } else {
          gl.stencilFunc(gl.ALWAYS, 0, 0xff);
          gl.stencilOp(gl.KEEP, gl.KEEP, gl.KEEP);
        }
      }
      const img = m.image ? images.get(m.image.id) : undefined;
      if (img && m.image) {
        bindImage(img.tex, samplers[m.image.tile ? 1 : 0][smoothImages ? 1 : 0]);
        gl.uniform1i(mu.tile, m.image.tile ? 1 : 0);
      }
      gl.uniform1i(mu.mode, m.mode === 3 && !img ? 0 : m.mode);
      gl.uniform1i(mu.gradRest, m.gradRest);
      if (m.d2u) gl.uniformMatrix3fv(mu.d2u, false, mat3(m.d2u));
      gl.uniform1i(mu.stopCount, m.stopCount);
      gl.uniform1fv(mu.stopPos, m.stopPos);
      gl.uniform4fv(mu.stopCol, m.stopCol);
      gl.bindVertexArray(m.vao);
      gl.drawElements(gl.TRIANGLES, m.count, gl.UNSIGNED_INT, 0);
    }
    if (stencil) gl.disable(gl.STENCIL_TEST);
    gl.bindVertexArray(null);
  };

  return {
    kind: 'webgl2',
    maxImageSide,
    setImage(id, image) {
      const old = images.get(id);
      if (old) {
        bindImage(noImage, samplers[0][0]);
        gl.deleteTexture(old.tex);
        images.delete(id);
      }
      if (!image) return;
      const tex = gl.createTexture();
      pixels(tex, image.width, image.height, image.rgba);
      images.set(id, { tex, bytes: image.rgba.byteLength });
    },
    setSmoothImages(on) {
      smoothImages = on;
    },
    setHeldFill(next) {
      held = next;
      for (const d of drawings.values()) for (const m of d.meshes) showHeld(m, d.drawingId, d.rev, held);
    },
    upload,
    drop,
    deform(id, positions) {
      const d = drawings.get(id);
      if (!d?.def) return;
      gl.bindBuffer(gl.ARRAY_BUFFER, d.def);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, positions);
    },
    setColours(next) {
      colours = next;
      for (const d of drawings.values()) applyColours(d);
    },
    setGradientStops(next) {
      gradients = packPreviewsOf(next);
      for (const d of drawings.values()) {
        for (const m of d.meshes) showStops(m, gradients);
        applyColours(d);
      }
    },
    setAntialias(on) {
      scene.samples = on ? maxSamples : 0;
      group.samples = on ? maxSamples : 0;
    },
    setSmoothOverlays(on) {
      prefOverlaySamples = on ? maxSamples : 0;
      overlayTarget.samples = prefOverlaySamples;
      overlayDrawn = null;
    },
    finish() {
      gl.finish();
      return Promise.resolve();
    },
    software: softwareGl(),
    scopesFit(draws, cameraToView, width, height, most) {
      const [W, H] = [gl.drawingBufferWidth, gl.drawingBufferHeight];
      if (!draws || W < 1 || H < 1 || width < 1 || height < 1) return 'none';
      mostBytes = Math.min(most, refusedBytes);
      const plan = planFor(draws, toDevicePixels(cameraToView, W / width, H / height), W, H);
      if (plan.images === 0) return 'none';
      const [w, h] = plan.capacity;
      const side = Math.min(
        Number(gl.getParameter(gl.MAX_TEXTURE_SIZE)),
        Number(gl.getParameter(gl.MAX_RENDERBUFFER_SIZE)),
      );
      if (plan.bytes > most || plan.bytes >= refusedBytes || Math.max(w, h) > side) return 'refused';
      if (group.w === w && group.h === h && scopes.holds(w, h, plan.images)) return 'fits';
      // An error from before is not this reservation's.
      const before = gl.getError();
      if (before !== gl.NO_ERROR) errorSeen = `GL error 0x${before.toString(16)}`;
      group.ensure(w, h);
      scopes.prepare(w, h);
      scopes.reserve(plan.images);
      if (gl.getError() !== gl.OUT_OF_MEMORY) return 'fits';
      refusedBytes = plan.bytes;
      scopes.release();
      group.ensure(W, H);
      return 'refused';
    },
    setEffectPicture(p) {
      still.set(p);
    },
    setPlaces: swarm.setPlaces,
    setSheet(sprites, sheet) {
      if (!sheet) {
        swarm.setSheet(sprites, null);
        return true;
      }
      if (Math.max(sheet.width, sheet.height) > maxImageSide) return false;
      // An error from before is not this image's.
      const before = gl.getError();
      if (before !== gl.NO_ERROR) errorSeen = `GL error 0x${before.toString(16)}`;
      swarm.setSheet(sprites, sheet);
      return gl.getError() !== gl.OUT_OF_MEMORY;
    },
    scopeBytes: () => group.bytes() + scopes.bytes(),
    frame(input: FrameInput) {
      const W = gl.drawingBufferWidth;
      const H = gl.drawingBufferHeight;
      if (W < 1 || H < 1 || input.width < 1 || input.height < 1) return;
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      const fresh = scene.w !== W || scene.h !== H || scene.samples !== scene.sizedSamples();
      const redraw = input.staticDirty || fresh;
      picture = [W, H];
      scene.ensure(W, H);
      // A picture with effects (form 1.11): what its scopes need, and the group as large as the widest of them.
      const toDevice = toDevicePixels(input.cameraToView, W / input.width, H / input.height);
      const draws = redraw && !input.effects ? (input.scene?.draws ?? null) : null;
      const plan: ScopesPlan | null = draws ? planFor(draws, toDevice, W, H) : null;
      if (redraw) {
        const [w, h] = plan?.capacity ?? [W, H];
        group.ensure(w, h);
        if (plan && plan.images > 0) {
          scopes.prepare(w, h);
          plain = 0;
        } else if (++plain === KEEP_SCOPES) scopes.release();
      }
      const stack = plan ? new ScopeStack<ScopeImage>(scopes, plan) : null;
      /** Where drawings go now: the innermost scope's image, or the picture. Its clip space holds the view in the
       *  middle. */
      const region = (): Region | null => stack?.region() ?? null;
      const toClip = (toView: Affine): Float32Array => {
        const m = drawingToClip(toView, input.width, input.height);
        const r = region();
        if (r && (r.w !== W || r.h !== H))
          for (let i = 0; i < 9; i += 3) {
            m[i] = ((m[i] ?? 0) * W) / r.w;
            m[i + 1] = ((m[i + 1] ?? 0) * H) / r.h;
          }
        return m;
      };
      // Consecutive drawings at the same reduced opacity (a shaded light table, SI-139) share one offscreen pass and
      // one composite: fewer passes, and their overlaps do not darken each other. Inside a scope every drawing goes
      // through the group, which has the samples and the stencil that a scope's image has not.
      let groupAlpha: number | null = null;
      const bindCurrent = () => {
        if (stack) stack.bind();
        else bindPicture();
      };
      const flushGroup = () => {
        if (groupAlpha === null) return;
        group.resolve();
        bindCurrent();
        scopes.plain(group.tex, groupAlpha);
        groupAlpha = null;
      };
      /** Binds where a drawing at `alpha` goes. */
      const paintAt = (alpha: number): Target => {
        const r = region();
        if (alpha >= 1 && !r) {
          flushGroup();
          return scene;
        }
        if (groupAlpha !== alpha) {
          flushGroup();
          gl.bindFramebuffer(gl.FRAMEBUFFER, group.drawFb());
          gl.viewport(0, 0, r?.w ?? W, r?.h ?? H);
          gl.clearColor(0, 0, 0, 0);
          gl.clear(gl.COLOR_BUFFER_BIT);
          groupAlpha = alpha;
        }
        return group;
      };
      const ops: LayerOps = {
        background(c) {
          bindPicture();
          gl.clearColor(
            (c[0] / 255) * (c[3] / 255),
            (c[1] / 255) * (c[3] / 255),
            (c[2] / 255) * (c[3] / 255),
            c[3] / 255,
          );
          gl.clear(gl.COLOR_BUFFER_BIT);
        },
        grid() {
          flushGroup();
          viewTris(input.grid, input.width, input.height);
        },
        drawing(e, how) {
          const found = entryParts(e, how, input, (id) => drawings.has(id));
          if (!found) return;
          counters.drawn++;
          const alpha =
            found.whole && !how?.mask
              ? Math.max(0, Math.min(1, e.opacity)) * (e.shade ? SHADE_OPACITY : 1)
              : 1;
          const target = paintAt(alpha);
          for (const p of found.parts) {
            const d = drawings.get(p.key);
            if (!d) continue;
            const stencil = found.whole && d.def ? target : null;
            drawMeshes(d, toClip(p.toView), e.tint, p.kind, p.data, stencil, how?.colour ?? null);
          }
        },
        particles(d, matrices, mask) {
          const shown = shownOf(d);
          const sheet = swarm.has(shown.stamp, shown.sprites) ? swarm.sheet(shown.sprites) : null;
          const camera = input.scene?.camera?.size;
          if (!camera || (!sheet && !d.background)) return;
          counters.drawn++;
          paintAt(mask ? 1 : d.opacity);
          const r = region();
          const of = { toDevice, camera, region: r, size: [r?.w ?? W, r?.h ?? H] as [number, number] };
          if (packSky(uniforms, d, of)) swarm.sky(uniforms);
          if (!sheet) return;
          packParticles(uniforms, d, heldMove(d, matrices, input), of, sheet);
          swarm.draw(shown.stamp, shown.sprites, uniforms);
        },
        begin(scope) {
          flushGroup();
          stack?.begin(scope);
        },
        end(scope, part) {
          flushGroup();
          stack?.end(scope, part);
        },
        picture() {
          flushGroup();
          const m = input.effects?.mode === 'picture' ? deviceToPicture(toDevice, input.effects.made) : null;
          if (!m) return;
          bindPicture();
          still.draw(m, H);
        },
        endStatic() {
          flushGroup();
          scene.resolve();
          gl.viewport(0, 0, W, H);
        },
        overlay() {
          const tris = input.overlay && input.overlay.vertexCount > 0 ? input.overlay : null;
          overlayTarget.samples =
            input.overlaySmooth === undefined ? prefOverlaySamples : input.overlaySmooth ? maxSamples : 0;
          // The moving part (F-40 step 3): drawn into its own target only when it changed (a drag moves it by its
          // transform: nothing uploaded), then composited over the overlay.
          const mv = input.moving && input.moving.tris.vertexCount > 0 ? input.moving : null;
          if (mv) {
            movingTarget.samples = mv.smooth ? maxSamples : 0;
            const m = mv.transform.join(',');
            const same =
              movingDrawn?.tris === mv.tris &&
              movingDrawn.m === m &&
              movingDrawn.w === W &&
              movingDrawn.h === H &&
              movingDrawn.samples === movingTarget.samples;
            movingTarget.ensure(W, H);
            if (!same) {
              gl.bindFramebuffer(gl.FRAMEBUFFER, movingTarget.drawFb());
              gl.clearColor(0, 0, 0, 0);
              gl.clear(gl.COLOR_BUFFER_BIT);
              viewTris(mv.tris, input.width, input.height, mv.transform, movingBuf);
              movingTarget.resolve();
              movingDrawn = { tris: mv.tris, m, w: W, h: H, samples: movingTarget.samples };
            }
          } else {
            movingDrawn = null;
          }
          // A Top or Side view's anchored still part, under the overlay's other triangles in the same target: an
          // unchanged set redrawn through a new mapping uploads nothing (form 1.5, canvas format §14.3).
          const an = input.anchored && input.anchored.tris.vertexCount > 0 ? input.anchored : null;
          const am = an ? an.planeToView.join(',') : '';
          if (tris || an) {
            const same =
              overlayDrawn?.tris === tris &&
              overlayDrawn.anchored === (an?.tris ?? null) &&
              overlayDrawn.m === am &&
              overlayDrawn.w === W &&
              overlayDrawn.h === H &&
              overlayDrawn.samples === overlayTarget.samples;
            overlayTarget.ensure(W, H);
            if (!same) {
              gl.bindFramebuffer(gl.FRAMEBUFFER, overlayTarget.drawFb());
              gl.clearColor(0, 0, 0, 0);
              gl.clear(gl.COLOR_BUFFER_BIT);
              if (an) anchorTris(an.tris, input.width, input.height, an.planeToView);
              viewTris(tris, input.width, input.height);
              overlayTarget.resolve();
              overlayDrawn = {
                tris,
                anchored: an?.tris ?? null,
                m: am,
                w: W,
                h: H,
                samples: overlayTarget.samples,
              };
            }
          } else {
            overlayDrawn = null;
          }
          gl.bindFramebuffer(gl.FRAMEBUFFER, null);
          gl.viewport(0, 0, W, H);
          gl.disable(gl.BLEND);
          composite(scene.tex, 1);
          gl.enable(gl.BLEND);
          if (tris || an) composite(overlayTarget.tex, 1);
          if (mv) composite(movingTarget.tex, 1);
          // The gesture's own feedback, small, straight onto the frame (F-40 step 3).
          const g = input.gesture && input.gesture.vertexCount > 0 ? input.gesture : null;
          if (g) viewTris(g, input.width, input.height, IDENTITY, gestureBuf);
        },
      };
      if (redraw) {
        counters.staticRedraws++;
        counters.drawn = 0;
      } else counters.staticReuses++;
      const ink = input.held && input.held.vertexCount > 0 ? input.held : null;
      drawFrame(
        input.scene,
        ops,
        (id) => drawings.has(id),
        redraw,
        input.effects?.mode,
        ink &&
          ((how) => {
            const target = paintAt(1);
            // A scope's region holds the view in its middle.
            const r = region() ?? { margin: [0, 0], w: W, h: H };
            const [a, b, c, d, e, f] = copyInView(how.copy, input.cameraToView) ?? IDENTITY;
            const [px, py] = [input.width / W, input.height / H];
            viewTris(
              ink,
              r.w * px,
              r.h * py,
              [a, b, c, d, e + r.margin[0] * px, f + r.margin[1] * py],
              heldBuf,
              how.colour,
              target,
            );
          }),
        input,
      );
    },
    stats(): BackendStats {
      let residentBytes =
        scene.bytes() +
        group.bytes() +
        overlayTarget.bytes() +
        movingTarget.bytes() +
        scopes.bytes() +
        swarm.bytes() +
        still.bytes();
      for (const d of drawings.values()) residentBytes += d.bytes;
      for (const i of images.values()) residentBytes += i.bytes;
      // Read at most every 250 ms: each read waits for the GPU (measured in a navigation frame's profile).
      const now = performance.now();
      if (now - errorReadAt >= 250) {
        errorReadAt = now;
        if (errorSeen) lastError = errorSeen;
        errorSeen = null;
        const e = gl.getError();
        // A lost context answers CONTEXT_LOST_WEBGL here: the loss is the event's to tell (its text, not this code).
        if (gl.isContextLost()) lastError = 'webgl2: context lost';
        else if (e !== gl.NO_ERROR) lastError = `GL error 0x${e.toString(16)}`;
      }
      return { kind: 'webgl2', residentBytes, residentDrawings: drawings.size, ...counters, lastError };
    },
    destroy() {
      for (const id of [...drawings.keys()]) drop(id);
      for (const i of images.values()) gl.deleteTexture(i.tex);
      images.clear();
      gl.deleteTexture(noImage);
      for (const s of samplers.flat()) gl.deleteSampler(s);
      scene.destroy();
      group.destroy();
      scopes.destroy();
      swarm.destroy();
      still.destroy();
      overlayTarget.destroy();
      movingTarget.destroy();
      gl.deleteProgram(meshProg);
      gl.deleteProgram(viewProg);
      gl.deleteProgram(anchorProg);
      gl.deleteProgram(compProg);
    },
  };
}
