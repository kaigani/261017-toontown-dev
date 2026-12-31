// The WebGPU back end (M4 C4.2b; ADR-0007 decision 3: same features as `webgl2.ts`; design note 2 §1, §3). Meshes as
// decoded (12-byte vertices; the slot is the first half of a uint16x2), per-drawing slot textures (06 §6.3), gradients
// per fragment, group opacity through an offscreen target (SI-139), cached static layers (06 §6.9), 4× MSAA.

import { IDENTITY, type Affine, type AnchorTris, type ViewTris } from './geometry';
import { showHeld, type HeldFill, type MappedMesh } from './fillPaint';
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
import { BackendUnavailable, type BackendStats, type FrameInput, type Renderer } from './renderer';
import { type SceneEntry } from './scene';
import type { DrawColour, SceneDraw } from './sceneDraws';
import { keepImages, MAX_SCOPE_BYTES, planScopes, ScopeStack, type Region, type ScopesPlan } from './scopes';
import { drawingToClip, KEEP_SCOPES, SHADE_OPACITY, toDevicePixels } from './webgl2';
import { deviceToPicture } from './webgl2Picture';
import { heldMove, packParticles, packSky, PARTICLE_FLOATS, shownOf } from './particleDraw';
import { createGpuParticles } from './webgpuParticles';
import { createGpuPicture } from './webgpuPicture';
import { unitColour } from './webgl2Scopes';
import { createGpuScopes, FX_WGSL, type GpuScopeImage } from './webgpuScopes';

/** WebGPU's API, when the page has one. */
export function webgpuApi(): GPU | null {
  return typeof navigator !== 'undefined' && 'gpu' in navigator ? navigator.gpu : null;
}

/** Samples with `display.antiAliasing` on (off: 1). */
const SAMPLES = 4;
/** Bytes of one draw's uniforms, padded to the dynamic-offset alignment. */
const DRAW_STRIDE = 512;

const MESH_WGSL = /* wgsl */ `
struct Draw {
  d2c0: vec4f, d2c1: vec4f, d2c2: vec4f,
  d2u0: vec4f, d2u1: vec4f, d2u2: vec4f,
  tint: vec4f,
  // coloured: 1 when an effect's colour transform applies; its eight numbers stand in places no other member uses
  // (the fourth of each matrix column, and flags.zw), so a draw's uniforms stay within one slot.
  mode: u32, stopCount: u32, coloured: f32, mapKind: u32,
  stopPos: array<vec4f, 4>,
  stopCol: array<vec4f, 16>,
  map: array<vec4f, 3>,
  // x: a gradient's unit map reads the rest point (1) or the deformed one (0: a skin's rigid fill, TTSK 1.1; 03 §7.5).
  // y: a texture is repeated (1).
  flags: vec4u,
};
${FX_WGSL}
@group(0) @binding(0) var<uniform> u: Draw;
@group(1) @binding(0) var slots: texture_2d<f32>;
@group(2) @binding(0) var img: texture_2d<f32>;
@group(2) @binding(1) var imgSampler: sampler;
struct VOut { @builtin(position) pos: vec4f, @location(0) @interpolate(flat) col: vec4f, @location(1) dpos: vec2f };
// A colour transform of effects (06 §3.2): on the straight colour, before the display's own tint and opacity.
fn coloured(c: vec4f) -> vec4f {
  return fx(
    c,
    vec4f(u.d2c0.w, u.d2c1.w, u.d2c2.w, u.d2u0.w),
    vec4f(u.d2u1.w, u.d2u2.w, bitcast<f32>(u.flags.z), bitcast<f32>(u.flags.w)),
  );
}
fn mapPos(p: vec2f) -> vec2f {
  // The preview's envelope in drawing units (design note 4 §6; envelope.ts packMap): 1 projective, 2 bilinear.
  if (u.mapKind == 1u) {
    var w = u.map[1].z * p.x + u.map[1].w * p.y + 1.0;
    // The kernel's signed denominator guard (Envelope::apply; finding C44B-R1S-06): no division by zero at the pole.
    if (abs(w) < 1e-12) { w = select(1e-12, -1e-12, w < 0.0); }
    return vec2f((u.map[0].x * p.x + u.map[0].y * p.y + u.map[0].z) / w,
                 (u.map[0].w * p.x + u.map[1].x * p.y + u.map[1].y) / w);
  }
  if (u.mapKind == 2u) {
    let s = (p.x - u.map[0].x) * u.map[0].z;
    let t = (p.y - u.map[0].y) * u.map[0].w;
    return u.map[1].xy + s * u.map[1].zw + t * u.map[2].xy + s * t * u.map[2].zw;
  }
  return p;
}
// q: where the vertex is drawn (design note 13 §4): a skin's deformed position, else p itself (the same buffer).
@vertex fn vs(@location(0) p: vec2f, @location(1) slot: vec2u, @location(2) q: vec2f) -> VOut {
  var o: VOut;
  let c = mat3x3f(u.d2c0.xyz, u.d2c1.xyz, u.d2c2.xyz) * vec3f(mapPos(q), 1.0);
  o.pos = vec4f(c.xy, 0.0, 1.0);
  o.col = textureLoad(slots, vec2i(i32(slot.x), 0), 0);
  o.dpos = select(q, p, u.flags.x == 1u);
  return o;
}
fn stopPos(i: u32) -> f32 { return u.stopPos[i / 4u][i % 4u]; }
// Between two stops, each weighted by its alpha, as the final renderer blends them (SI-271).
fn between(a: vec4f, b: vec4f, t: f32) -> vec4f {
  let alpha = mix(a.a, b.a, t);
  if (alpha <= 0.0) { return mix(a, b, t); }
  return vec4f(mix(a.rgb * a.a, b.rgb * b.a, t) / alpha, alpha);
}
fn gradient(t0: f32) -> vec4f {
  let t = clamp(t0, 0.0, 1.0);
  var c = u.stopCol[0];
  if (t <= stopPos(0u)) { return c; }
  for (var i = 1u; i < 16u; i++) {
    if (i >= u.stopCount) { break; }
    let p0 = stopPos(i - 1u);
    let p1 = stopPos(i);
    if (t <= p1) { return between(u.stopCol[i - 1u], u.stopCol[i], clamp((t - p0) / max(p1 - p0, 1e-6), 0.0, 1.0)); }
    c = u.stopCol[i];
  }
  return c;
}
// A texture (design note 3 §6.1): premultiplied pixels; with tiling off the unit square alone, its edges covered over a
// pixel.
fn image(q: vec2f) -> vec4f {
  var t = textureSampleLevel(img, imgSampler, q, 0.0);
  if (u.coloured > 0.0 && t.a > 0.0) {
    let s = coloured(vec4f(min(t.rgb / t.a, vec3f(1.0)), t.a));
    t = vec4f(s.rgb * s.a, s.a);
  }
  if (u.flags.y == 1u) { return t; }
  let w = max(vec2f(length(vec2f(dpdx(q.x), dpdy(q.x))), length(vec2f(dpdx(q.y), dpdy(q.y)))), vec2f(1e-9));
  let c = clamp(q / w + 0.5, vec2f(0.0), vec2f(1.0)) * clamp((1.0 - q) / w + 0.5, vec2f(0.0), vec2f(1.0));
  return t * c.x * c.y;
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
  if (u.mode == 3u) {
    let t = image((mat3x3f(u.d2u0.xyz, u.d2u1.xyz, u.d2u2.xyz) * vec3f(i.dpos, 1.0)).xy);
    if (u.tint.a > 0.0) { return vec4f(u.tint.rgb * t.a, t.a); }
    return t;
  }
  var c = i.col;
  if (u.mode != 0u) {
    let q = mat3x3f(u.d2u0.xyz, u.d2u1.xyz, u.d2u2.xyz) * vec3f(i.dpos, 1.0);
    var t = q.x;
    if (u.mode == 2u) { t = length(q.xy - vec2f(0.5)) / 0.5; }
    c = gradient(t);
  }
  if (u.coloured > 0.0) {
    c = coloured(c);
    // A solid colour is a whole number again, as the renderer's is.
    if (u.mode == 0u) { c = floor(c * 255.0 + 0.5) / 255.0; }
  }
  if (u.tint.a > 0.0) { c = vec4f(u.tint.rgb, c.a); }
  return vec4f(c.rgb * c.a, c.a);
}`;

const VIEW_WGSL = /* wgsl */ `
struct V { size: vec4f, m0: vec4f, m1: vec4f, mult: vec4f, add: vec4f };
@group(0) @binding(0) var<uniform> v: V;
struct VOut { @builtin(position) pos: vec4f, @location(0) col: vec4f };
@vertex fn vs(@location(0) p0: vec2f, @location(1) c: vec4f) -> VOut {
  var o: VOut;
  // The affine [a, b, c, d, e, f] as m0 = (a, b, c, d), m1 = (e, f): the moving part's transform (F-40 step 3).
  let p = vec2f(v.m0.x * p0.x + v.m0.z * p0.y + v.m1.x, v.m0.y * p0.x + v.m0.w * p0.y + v.m1.y);
  o.pos = vec4f(p.x / v.size.x * 2.0 - 1.0, 1.0 - p.y / v.size.y * 2.0, 0.0, 1.0);
  o.col = c;
  return o;
}
// The anchored overlay (form 1.5, canvas format §14.3): the anchor through the view's mapping, then its offset.
@vertex fn vsa(@location(0) p0: vec2f, @location(1) c: vec4f, @location(2) off: vec2f) -> VOut {
  var o: VOut;
  let p = vec2f(v.m0.x * p0.x + v.m0.z * p0.y + v.m1.x, v.m0.y * p0.x + v.m0.w * p0.y + v.m1.y) + off;
  o.pos = vec4f(p.x / v.size.x * 2.0 - 1.0, 1.0 - p.y / v.size.y * 2.0, 0.0, 1.0);
  o.col = c;
  return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
  var c = i.col;
  // An effect's colour on ink held under it (M7 C7.2b).
  if (v.m1.z > 0.0 && c.a > 0.0) {
    c = floor(clamp(c * v.mult + v.add, vec4f(0.0), vec4f(1.0)) * 255.0 + 0.5) / 255.0;
  }
  return vec4f(c.rgb * c.a, c.a);
}`;

const COMP_WGSL = /* wgsl */ `
struct C { alpha: vec4f };
@group(0) @binding(0) var<uniform> c: C;
@group(1) @binding(0) var tex: texture_2d<f32>;
struct VOut { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VOut {
  var o: VOut;
  let p = vec2f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u));
  o.pos = vec4f(p, 0.0, 1.0);
  o.uv = vec2f((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
  return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
  let d = vec2i(textureDimensions(tex));
  let xy = clamp(vec2i(i.uv * vec2f(d)), vec2i(0), d - vec2i(1));
  return textureLoad(tex, xy, 0) * c.alpha.x;
}`;

interface GpuMesh extends MappedMesh {
  vbo: GPUBuffer;
  ibo: GPUBuffer;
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
  /** Where it is drawn: a skin's deformed vertices (its buffer and byte offset), else null (its own vertices). */
  def: { buf: GPUBuffer; offset: number } | null;
  /** 0 for a skin's rigid gradient, else 1. */
  gradRest: number;
  /** A skin's solid record or rigid gradient (design note 12 §10; ruling F-125): drawn once per sample, its union, by a
   *  stencil test, so a fold of a translucent paint does not darken. */
  once: boolean;
}

interface GpuDrawing {
  meshes: GpuMesh[];
  /** A skin's deformed vertices, written by `deform`; null for TTRD. */
  def: GPUBuffer | null;
  slots: GPUTexture;
  slotGroup: GPUBindGroup;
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
  samples = SAMPLES;
  private sized = 0;
  msaa: GPUTexture | null = null;
  resolve: GPUTexture | null = null;
  group: GPUBindGroup | null = null;
  w = 0;
  h = 0;
  /** The stencil (a target that draws skins, F-125), with the colour's sample count, and the last record number. */
  private stencilTex: GPUTexture | null = null;
  ref = 255;
  constructor(
    private readonly device: GPUDevice,
    private readonly format: GPUTextureFormat,
    private readonly layout: GPUBindGroupLayout,
    private readonly stencil = false,
  ) {}
  ensure(w: number, h: number) {
    if (w === this.w && h === this.h && this.resolve && this.sized === this.samples) return;
    this.sized = this.samples;
    this.msaa?.destroy();
    this.resolve?.destroy();
    this.stencilTex?.destroy();
    this.stencilTex = this.stencil
      ? this.device.createTexture({
          size: [w, h],
          format: 'stencil8',
          sampleCount: this.samples > 1 ? this.samples : 1,
          usage: GPUTextureUsage.RENDER_ATTACHMENT,
        })
      : null;
    this.ref = 255;
    this.w = w;
    this.h = h;
    this.msaa =
      this.samples > 1
        ? this.device.createTexture({
            size: [w, h],
            format: this.format,
            sampleCount: this.samples,
            usage: GPUTextureUsage.RENDER_ATTACHMENT,
          })
        : null;
    this.resolve = this.device.createTexture({
      size: [w, h],
      format: this.format,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    });
    this.group = this.device.createBindGroup({
      layout: this.layout,
      entries: [{ binding: 0, resource: this.resolve.createView() }],
    });
  }
  attachment(load: 'clear' | 'load', clear: GPUColor = [0, 0, 0, 0]): GPURenderPassColorAttachment {
    if (!this.resolve) throw new Error('target not sized');
    if (!this.msaa)
      return { view: this.resolve.createView(), loadOp: load, storeOp: 'store', clearValue: clear };
    return {
      view: this.msaa.createView(),
      resolveTarget: this.resolve.createView(),
      loadOp: load,
      storeOp: 'store',
      clearValue: clear,
    };
  }
  /** The stencil attachment, cleared (`clear`) or kept. */
  stencilAttachment(clear: boolean): GPURenderPassDepthStencilAttachment {
    if (!this.stencilTex) throw new Error('target has no stencil');
    return {
      view: this.stencilTex.createView(),
      stencilLoadOp: clear ? 'clear' : 'load',
      stencilStoreOp: 'store',
      stencilClearValue: 0,
    };
  }
  bytes() {
    return this.w * this.h * this.pixelBytes();
  }
  pixelBytes() {
    const n = this.samples > 1 ? this.samples : 0;
    return 4 * (1 + n) + (this.stencil ? Math.max(1, n) : 0);
  }
  destroy() {
    this.msaa?.destroy();
    this.resolve?.destroy();
    this.stencilTex?.destroy();
  }
}

/** Whether the adapter draws without a graphics device, by its own report. */
function softwareAdapter(adapter: GPUAdapter): boolean {
  // The report moved from the adapter to its description; either may be missing.
  const reports: { isFallbackAdapter?: boolean }[] = [adapter.info, adapter as object];
  return reports.some((r) => r.isFallbackAdapter === true);
}

export async function createWebGPU(canvas: HTMLCanvasElement): Promise<Renderer> {
  const gpu = webgpuApi();
  if (!gpu) throw new BackendUnavailable('webgpu', 'no WebGPU API');
  const adapter = await gpu.requestAdapter();
  if (!adapter) throw new BackendUnavailable('webgpu', 'no adapter');
  const device = await adapter.requestDevice();
  const context = canvas.getContext('webgpu');
  if (!context) throw new BackendUnavailable('webgpu', 'no WebGPU canvas context');
  const format = gpu.getPreferredCanvasFormat();
  context.configure({
    device,
    format,
    alphaMode: 'opaque',
    usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC,
  });

  const premul: GPUBlendState = {
    color: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' },
    alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' },
  };
  const uniformLayout = device.createBindGroupLayout({
    entries: [
      {
        binding: 0,
        visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT,
        buffer: { type: 'uniform', hasDynamicOffset: true },
      },
    ],
  });
  const textureLayout = device.createBindGroupLayout({
    entries: [
      {
        binding: 0,
        visibility: GPUShaderStage.VERTEX | GPUShaderStage.FRAGMENT,
        texture: { sampleType: 'float' },
      },
    ],
  });
  const imageLayout = device.createBindGroupLayout({
    entries: [
      { binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float' } },
      { binding: 1, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'filtering' } },
    ],
  });
  const meshModule = device.createShaderModule({ code: MESH_WGSL });
  const viewModule = device.createShaderModule({ code: VIEW_WGSL });
  const compModule = device.createShaderModule({ code: COMP_WGSL });
  // Pipelines carry their sample count: one set per count (display.antiAliasing on: 4, off: 1), built when first used.
  const pipelineSets = new Map<
    number,
    {
      mesh: GPURenderPipeline;
      /** The mesh pipeline in a pass with a stencil (F-125): a record drawn once per sample, and any other record. */
      meshOnce: GPURenderPipeline;
      meshAny: GPURenderPipeline;
      view: GPURenderPipeline;
      /** Held ink in a pass with a stencil: each sample once, however its triangles overlap. */
      viewOnce: GPURenderPipeline;
      anchor: GPURenderPipeline;
      compBlend: GPURenderPipeline;
      compCopy: GPURenderPipeline;
    }
  >();
  const pipelines = (count: number) => {
    const have = pipelineSets.get(count);
    if (have) return have;
    const meshLayout = device.createPipelineLayout({
      bindGroupLayouts: [uniformLayout, textureLayout, imageLayout],
    });
    const meshPipelineWith = (depthStencil?: GPUDepthStencilState) =>
      device.createRenderPipeline({
        layout: meshLayout,
        vertex: {
          module: meshModule,
          entryPoint: 'vs',
          buffers: [
            {
              arrayStride: VERTEX_LEN,
              attributes: [
                { shaderLocation: 0, offset: 0, format: 'float32x2' },
                { shaderLocation: 1, offset: 8, format: 'uint16x2' },
              ],
            },
            { arrayStride: VERTEX_LEN, attributes: [{ shaderLocation: 2, offset: 0, format: 'float32x2' }] },
          ],
        },
        fragment: { module: meshModule, entryPoint: 'fs', targets: [{ format, blend: premul }] },
        multisample: { count },
        ...(depthStencil ? { depthStencil } : {}),
      });
    const meshPipeline = meshPipelineWith();
    // Design note 12 §10: test "not equal r", replace with r (the record's number, `setStencilReference`).
    const stencilFace = (once: boolean): GPUStencilFaceState => ({
      compare: once ? 'not-equal' : 'always',
      passOp: once ? 'replace' : 'keep',
      failOp: 'keep',
      depthFailOp: 'keep',
    });
    const stencilState = (once: boolean): GPUDepthStencilState => ({
      format: 'stencil8',
      stencilFront: stencilFace(once),
      stencilBack: stencilFace(once),
      stencilReadMask: 0xff,
      stencilWriteMask: 0xff,
    });
    const meshStencil = (once: boolean) => meshPipelineWith(stencilState(once));
    const meshOnce = meshStencil(true);
    const meshAny = meshStencil(false);
    const viewPipelineWith = (depthStencil?: GPUDepthStencilState) =>
      device.createRenderPipeline({
        layout: device.createPipelineLayout({ bindGroupLayouts: [uniformLayout] }),
        vertex: {
          module: viewModule,
          entryPoint: 'vs',
          buffers: [
            {
              arrayStride: 24,
              attributes: [
                { shaderLocation: 0, offset: 0, format: 'float32x2' },
                { shaderLocation: 1, offset: 8, format: 'float32x4' },
              ],
            },
          ],
        },
        fragment: { module: viewModule, entryPoint: 'fs', targets: [{ format, blend: premul }] },
        multisample: { count },
        ...(depthStencil ? { depthStencil } : {}),
      });
    const anchorPipeline = device.createRenderPipeline({
      layout: device.createPipelineLayout({ bindGroupLayouts: [uniformLayout] }),
      vertex: {
        module: viewModule,
        entryPoint: 'vsa',
        buffers: [
          {
            arrayStride: 32,
            attributes: [
              { shaderLocation: 0, offset: 0, format: 'float32x2' },
              { shaderLocation: 2, offset: 8, format: 'float32x2' },
              { shaderLocation: 1, offset: 16, format: 'float32x4' },
            ],
          },
        ],
      },
      fragment: { module: viewModule, entryPoint: 'fs', targets: [{ format, blend: premul }] },
      multisample: { count },
    });
    const compPipeline = (blend: boolean) =>
      device.createRenderPipeline({
        layout: device.createPipelineLayout({ bindGroupLayouts: [uniformLayout, textureLayout] }),
        vertex: { module: compModule, entryPoint: 'vs' },
        fragment: {
          module: compModule,
          entryPoint: 'fs',
          targets: blend ? [{ format, blend: premul }] : [{ format }],
        },
        multisample: { count },
      });
    const compBlend = compPipeline(true);
    const compCopy = compPipeline(false);
    const set = {
      mesh: meshPipeline,
      meshOnce,
      meshAny,
      view: viewPipelineWith(),
      viewOnce: viewPipelineWith(stencilState(true)),
      anchor: anchorPipeline,
      compBlend,
      compCopy,
    };
    pipelineSets.set(count, set);
    return set;
  };
  let samples = SAMPLES;
  /** The canvas pass's samples (display.smoothToolOverlays): the overlay is drawn there. */
  let overlaySamples = SAMPLES;
  /** The preference's samples for the overlay; a scene view's answer decides its own (F-45 item 4). */
  let prefOverlaySamples = SAMPLES;
  /** The view triangles last written to the view buffer, and where (F-40 step 3: written only when they change). */
  let written: {
    grid: ViewTris | null;
    overlay: ViewTris | null;
    moving: ViewTris | null;
    anchored: AnchorTris | null;
    layout: string;
  } = {
    grid: null,
    overlay: null,
    moving: null,
    anchored: null,
    layout: '',
  };
  let movingDrawn: { tris: ViewTris; m: string; w: number; h: number; samples: number } | null = null;

  let uniforms = device.createBuffer({
    size: DRAW_STRIDE * 64,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });
  let uniformGroup = device.createBindGroup({
    layout: uniformLayout,
    entries: [{ binding: 0, resource: { buffer: uniforms, size: DRAW_STRIDE } }],
  });
  let staging = new Float32Array((DRAW_STRIDE * 64) / 4);
  let viewBuffer = device.createBuffer({
    size: 1 << 16,
    usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
  });

  // The targets drawings are drawn into carry a stencil (a skin's records are drawn once per sample, F-125).
  const scene = new Target(device, format, textureLayout, true);
  const group = new Target(device, format, textureLayout, true);
  // The moving part's own target (F-40 step 3).
  const movingTarget = new Target(device, format, textureLayout);
  let canvasMsaa: GPUTexture | null = null;
  const drawings = new Map<string, GpuDrawing>();
  let colours: Record<string, FormatRgba> = {};
  let gradients: ReadonlyMap<string, PackedStops> = new Map();
  const counters = { drawn: 0, staticRedraws: 0, staticReuses: 0 };
  let lastError: string | null = null;
  device.addEventListener('uncapturederror', (e) => {
    lastError = e.error.message;
  });
  // A lost device is told by its promise at once (F-78 item 4); nothing is restored (the summary's `lastError`).
  void device.lost.then((info) => {
    lastError = `webgpu: device lost (${info.reason}): ${info.message}`;
  });

  // The textures (design note 3 §6.1), each with its bind groups by sampler: repeated or not, smooth or not.
  const images = new Map<string, { tex: GPUTexture; bytes: number; groups: Map<string, GPUBindGroup> }>();
  let smoothImages = true;
  let held: HeldFill | null = null;
  const samplers = new Map<string, GPUSampler>();
  const samplerKey = (tile: boolean) =>
    `${tile ? 'repeat' : 'clamp-to-edge'}/${smoothImages ? 'linear' : 'nearest'}`;
  const samplerOf = (tile: boolean) => {
    const key = samplerKey(tile);
    const known = samplers.get(key);
    if (known) return known;
    const mode: GPUAddressMode = tile ? 'repeat' : 'clamp-to-edge';
    const filter: GPUFilterMode = smoothImages ? 'linear' : 'nearest';
    const s = device.createSampler({
      addressModeU: mode,
      addressModeV: mode,
      magFilter: filter,
      minFilter: filter,
    });
    samplers.set(key, s);
    return s;
  };
  const imageTexture = (w: number, h: number, rgba: Uint8Array) => {
    const tex = device.createTexture({
      size: [w, h],
      format: 'rgba8unorm',
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
    });
    device.queue.writeTexture({ texture: tex }, rgba, { bytesPerRow: w * 4 }, [w, h]);
    return tex;
  };
  const imageGroup = (tex: GPUTexture, tile: boolean) =>
    device.createBindGroup({
      layout: imageLayout,
      entries: [
        { binding: 0, resource: tex.createView() },
        { binding: 1, resource: samplerOf(tile) },
      ],
    });
  const noImage = imageTexture(1, 1, new Uint8Array(4));
  const noImageGroup = imageGroup(noImage, false);
  // The images of the scopes of a picture with effects (M7 C7.2b), and the redraws since the last one.
  const scopes = createGpuScopes(device, format, uniformLayout, premul, noImage);
  let plain = 0;
  /** The least need the device has refused: that much or more is not asked of it again; and whether it is answering. */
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
  let reserving = false;
  const still = createGpuPicture(device, format, uniformLayout, premul);
  const swarm = createGpuParticles(device, format, uniformLayout, premul);
  const block = new Float32Array(PARTICLE_FLOATS);
  const groupOf = (m: GpuMesh): GPUBindGroup | null => {
    const img = m.image ? images.get(m.image.id) : undefined;
    if (!img || !m.image) return null;
    const key = samplerKey(m.image.tile);
    const known = img.groups.get(key);
    if (known) return known;
    const g = imageGroup(img.tex, m.image.tile);
    img.groups.set(key, g);
    return g;
  };

  const writeSlots = (d: GpuDrawing) => {
    device.queue.writeTexture({ texture: d.slots }, d.slotValues, { bytesPerRow: d.slotValues.byteLength }, [
      Math.max(1, d.slotIds.length),
      1,
    ]);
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
    if (changed) writeSlots(d);
  };
  const buffer = (data: Uint8Array | Uint32Array, usage: number) => {
    const size = Math.max(4, Math.ceil(data.byteLength / 4) * 4);
    const b = device.createBuffer({ size, usage: usage | GPUBufferUsage.COPY_DST, mappedAtCreation: true });
    new Uint8Array(b.getMappedRange()).set(new Uint8Array(data.buffer, data.byteOffset, data.byteLength));
    b.unmap();
    return b;
  };
  const drop = (id: string) => {
    const d = drawings.get(id);
    if (!d) return;
    for (const m of d.meshes) {
      m.vbo.destroy();
      m.ibo.destroy();
    }
    d.slots.destroy();
    d.def?.destroy();
    drawings.delete(id);
  };
  const upload = (id: string, dd: DecodedDrawing) => {
    drop(id);
    const n = Math.max(1, dd.slots.length);
    const slotValues = new Uint8Array(n * 4);
    dd.slots.forEach((s, i) => {
      slotValues.set(s.rgba, i * 4);
    });
    const slots = device.createTexture({
      size: [n, 1],
      format: 'rgba8unorm',
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
    });
    const slotGroup = device.createBindGroup({
      layout: textureLayout,
      entries: [{ binding: 0, resource: slots.createView() }],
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
      def: null,
      gradRest: 1,
      once: false,
    };
    // A skin (design note 13 §4): one buffer of its deformed vertices, at rest until the first `deform`.
    const defAt: number[] = [];
    let def: GPUBuffer | null = null;
    if (dd.skin) {
      const rest = new Uint8Array(dd.skin.vertexCount * VERTEX_LEN);
      let at = 0;
      for (const r of dd.records) {
        defAt.push(at);
        if (r.kind === 'bitmap') continue;
        rest.set(r.vertices, at);
        at += r.vertices.byteLength;
      }
      def = buffer(rest, GPUBufferUsage.VERTEX);
      bytes += rest.byteLength;
    }
    for (const [i, r] of dd.records.entries()) {
      if (r.kind === 'bitmap') {
        const v = new DataView(new ArrayBuffer(4 * VERTEX_LEN));
        for (let i = 0; i < 4; i++) {
          v.setFloat32(i * VERTEX_LEN, r.quad[i * 2] ?? 0, true);
          v.setFloat32(i * VERTEX_LEN + 4, r.quad[i * 2 + 1] ?? 0, true);
          v.setUint16(i * VERTEX_LEN + 8, r.slot, true);
        }
        meshes.push({
          vbo: buffer(new Uint8Array(v.buffer), GPUBufferUsage.VERTEX),
          ibo: buffer(new Uint32Array([0, 1, 2, 0, 2, 3]), GPUBufferUsage.INDEX),
          count: 6,
          ...none,
        });
        bytes += 4 * VERTEX_LEN + 24;
        continue;
      }
      if (r.indices.length === 0) continue;
      const base = {
        vbo: buffer(r.vertices, GPUBufferUsage.VERTEX),
        ibo: buffer(r.indices, GPUBufferUsage.INDEX),
        count: r.indices.length,
        def: def ? { buf: def, offset: defAt[i] ?? 0 } : null,
      };
      bytes += r.vertices.byteLength + r.indices.byteLength;
      if (r.kind === 'solid') {
        meshes.push({ ...none, ...base, once: def !== null });
      } else if (r.kind === 'texture') {
        meshes.push({
          ...none,
          ...base,
          mode: 3,
          d2u: r.drawingToUnit,
          ownD2u: r.drawingToUnit,
          tag: r.tag ?? 0,
          image: { id: r.imageId, tile: r.tile },
        });
      } else {
        const own = packStops(r.stops);
        meshes.push({
          ...base,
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
      }
    }
    const d: GpuDrawing = {
      meshes,
      def,
      slots,
      slotGroup,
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
    writeSlots(d);
    applyColours(d);
    drawings.set(id, d);
  };

  return {
    kind: 'webgpu',
    maxImageSide: device.limits.maxTextureDimension2D,
    setImage(id, image) {
      images.get(id)?.tex.destroy();
      images.delete(id);
      if (!image) return;
      images.set(id, {
        tex: imageTexture(image.width, image.height, image.rgba),
        bytes: image.rgba.byteLength,
        groups: new Map(),
      });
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
      if (d?.def) device.queue.writeBuffer(d.def, 0, positions);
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
      samples = on ? SAMPLES : 1;
    },
    setSmoothOverlays(on) {
      prefOverlaySamples = on ? SAMPLES : 1;
    },
    finish() {
      return device.queue.onSubmittedWorkDone();
    },
    software: softwareAdapter(adapter),
    scopesFit(draws, cameraToView, width, height, most) {
      const [W, H] = [canvas.width, canvas.height];
      if (!draws || W < 1 || H < 1 || width < 1 || height < 1) return 'none';
      mostBytes = Math.min(most, refusedBytes);
      const plan = planFor(draws, toDevicePixels(cameraToView, W / width, H / height), W, H);
      if (plan.images === 0) return 'none';
      if (reserving) return 'pending';
      const [w, h] = plan.capacity;
      if (
        plan.bytes > most ||
        plan.bytes >= refusedBytes ||
        Math.max(w, h) > device.limits.maxTextureDimension2D
      )
        return 'refused';
      group.samples = samples;
      if (group.w === w && group.h === h && scopes.holds(w, h, plan.images)) return 'fits';
      reserving = true;
      device.pushErrorScope('out-of-memory');
      group.ensure(w, h);
      scopes.prepare(w, h);
      scopes.reserve(plan.images);
      const done = (refused: boolean) => {
        reserving = false;
        if (!refused) return;
        refusedBytes = plan.bytes;
        scopes.release();
        group.ensure(canvas.width, canvas.height);
      };
      device.popErrorScope().then(
        (e) => {
          done(e !== null);
        },
        // A lost device answers nothing: its loss is told elsewhere.
        () => {
          done(false);
        },
      );
      return 'pending';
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
      if (Math.max(sheet.width, sheet.height) > device.limits.maxTextureDimension2D) return false;
      device.pushErrorScope('out-of-memory');
      swarm.setSheet(sprites, sheet);
      // A lost device answers nothing: its loss is told elsewhere.
      return device.popErrorScope().then(
        (e) => e === null,
        () => true,
      );
    },
    scopeBytes: () => group.bytes() + scopes.bytes(),
    frame(input: FrameInput) {
      const W = canvas.width;
      const H = canvas.height;
      if (W < 1 || H < 1 || input.width < 1 || input.height < 1) return;
      scene.samples = samples;
      group.samples = samples;
      overlaySamples =
        input.overlaySmooth === undefined ? prefOverlaySamples : input.overlaySmooth ? SAMPLES : 1;
      const fresh = scene.w !== W || scene.h !== H;
      const redraw = input.staticDirty || fresh;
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
      const pl = pipelines(samples);
      if (
        samples > 1 &&
        (canvasMsaa?.width !== W || canvasMsaa.height !== H || canvasMsaa.sampleCount !== overlaySamples)
      ) {
        canvasMsaa?.destroy();
        canvasMsaa = device.createTexture({
          size: [W, H],
          format,
          sampleCount: overlaySamples,
          usage: GPUTextureUsage.RENDER_ATTACHMENT,
        });
      }
      // One uniform slot per draw this frame; written once before submit.
      let slot = 0;
      // The grid's and the overlay's triangles, written to the view buffer before any pass is encoded.
      const pad = (n: number) => Math.ceil(n / 256) * 256;
      const grid = input.grid && input.grid.vertexCount > 0 ? input.grid : null;
      const over = input.overlay && input.overlay.vertexCount > 0 ? input.overlay : null;
      const mv = input.moving && input.moving.tris.vertexCount > 0 ? input.moving : null;
      const gridData = grid?.float32 ?? null;
      const overlayData = over?.float32 ?? null;
      const movingData = mv?.tris.float32 ?? null;
      const gestureData = input.gesture && input.gesture.vertexCount > 0 ? input.gesture.float32 : null;
      const gridAt = 0;
      const overlayAt = pad(gridData?.byteLength ?? 0);
      const movingAt = overlayAt + pad(overlayData?.byteLength ?? 0);
      // A Top or Side view's anchored still part (form 1.5, §14.3): written when its triangles change, drawn through the
      // answer's mapping (a pan writes nothing).
      const an = input.anchored && input.anchored.tris.vertexCount > 0 ? input.anchored : null;
      const anchoredData = an?.tris.float32 ?? null;
      const anchoredAt = movingAt + pad(movingData?.byteLength ?? 0);
      const gestureAt = anchoredAt + pad(anchoredData?.byteLength ?? 0);
      const ink = redraw && input.held && input.held.vertexCount > 0 ? input.held.float32 : null;
      const inkAt = gestureAt + pad(gestureData?.byteLength ?? 0);
      const need = inkAt + pad(ink?.byteLength ?? 0);
      const layout = `${String(overlayAt)}/${String(movingAt)}/${String(anchoredAt)}`;
      if (need > viewBuffer.size) {
        viewBuffer.destroy();
        viewBuffer = device.createBuffer({
          size: Math.max(need, viewBuffer.size * 2),
          usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST,
        });
        written = { grid: null, overlay: null, moving: null, anchored: null, layout: '' };
      }
      // Each part is written when its triangles changed or moved in the buffer, not at every frame (F-40 step 3).
      const relaid = layout !== written.layout;
      if (gridData && (relaid || written.grid !== grid))
        device.queue.writeBuffer(viewBuffer, gridAt, gridData);
      if (overlayData && (relaid || written.overlay !== over))
        device.queue.writeBuffer(viewBuffer, overlayAt, overlayData);
      if (movingData && mv && (relaid || written.moving !== mv.tris))
        device.queue.writeBuffer(viewBuffer, movingAt, movingData);
      if (anchoredData && an && (relaid || written.anchored !== an.tris))
        device.queue.writeBuffer(viewBuffer, anchoredAt, anchoredData);
      written = { grid, overlay: over, moving: mv?.tris ?? null, anchored: an?.tris ?? null, layout };
      // The gesture's own feedback: small, written every frame it is drawn.
      if (gestureData) device.queue.writeBuffer(viewBuffer, gestureAt, gestureData);
      if (ink) device.queue.writeBuffer(viewBuffer, inkAt, ink);
      // Passes already encoded name the buffer they were encoded with: a smaller one is written and destroyed after the
      // frame is submitted.
      const outgrown: GPUBuffer[] = [];
      const ensureUniforms = (n: number) => {
        if ((n + 1) * DRAW_STRIDE <= uniforms.size) return;
        outgrown.push(uniforms);
        const size = Math.max(uniforms.size * 2, (n + 1) * DRAW_STRIDE);
        uniforms = device.createBuffer({ size, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
        uniformGroup = device.createBindGroup({
          layout: uniformLayout,
          entries: [{ binding: 0, resource: { buffer: uniforms, size: DRAW_STRIDE } }],
        });
        const grown = new Float32Array(size / 4);
        grown.set(staging);
        staging = grown;
      };
      const nextSlot = (fill: (f: Float32Array) => void) => {
        ensureUniforms(slot);
        const f = staging.subarray((slot * DRAW_STRIDE) / 4, ((slot + 1) * DRAW_STRIDE) / 4);
        f.fill(0);
        fill(f);
        return slot++ * DRAW_STRIDE;
      };
      const encoder = device.createCommandEncoder();
      let pass: GPURenderPassEncoder | null = null;
      /** The part of the target the open pass draws into, from its top left: a scope's region, else the view. */
      let port: [number, number] = [W, H];
      const begin = (a: GPURenderPassColorAttachment) => {
        pass?.end();
        pass = encoder.beginRenderPass({ colorAttachments: [a] });
        pass.setViewport(0, 0, port[0], port[1], 0, 1);
        return pass;
      };
      /** A pass on `t` with its stencil, kept or cleared (F-125). */
      const stencilPass = (t: Target, clear: boolean) => {
        pass?.end();
        pass = encoder.beginRenderPass({
          colorAttachments: [t.attachment('load')],
          depthStencilAttachment: t.stencilAttachment(clear),
        });
        pass.setViewport(0, 0, port[0], port[1], 0, 1);
        return pass;
      };
      const viewTris = (
        data: Float32Array | null,
        offset: number,
        set = pl,
        m: Affine = IDENTITY,
        size: readonly [number, number] = [input.width, input.height],
        fx: DrawColour | null = null,
        /** The pass's target, for ink that covers each sample once; null: no stencil. */
        once: Target | null = null,
      ) => {
        if (!data || !pass) return;
        const u = nextSlot((f) => {
          f[0] = size[0];
          f[1] = size[1];
          if (fx) {
            const c = unitColour(fx);
            f[10] = 1;
            f.set(c.mult, 12);
            f.set(c.add, 16);
          }
          f[4] = m[0];
          f[5] = m[1];
          f[6] = m[2];
          f[7] = m[3];
          f[8] = m[4];
          f[9] = m[5];
        });
        let p: GPURenderPassEncoder = pass;
        if (once) {
          const clear = once.ref >= 255;
          p = stencilPass(once, clear);
          once.ref = clear ? 1 : once.ref + 1;
          p.setStencilReference(once.ref);
        }
        p.setPipeline(once ? set.viewOnce : set.view);
        p.setBindGroup(0, uniformGroup, [u]);
        p.setVertexBuffer(0, viewBuffer, offset, data.byteLength);
        p.draw(data.length / 6);
        if (once) begin(once.attachment('load'));
      };
      const anchoredTris = (set: typeof pl) => {
        if (!anchoredData || !an || !pass) return;
        const m = an.planeToView;
        const u = nextSlot((f) => {
          f[0] = input.width;
          f[1] = input.height;
          f[4] = m[0];
          f[5] = m[1];
          f[6] = m[2];
          f[7] = m[3];
          f[8] = m[4];
          f[9] = m[5];
        });
        pass.setPipeline(set.anchor);
        pass.setBindGroup(0, uniformGroup, [u]);
        pass.setVertexBuffer(0, viewBuffer, anchoredAt, anchoredData.byteLength);
        pass.draw(anchoredData.length / 8);
      };
      const composite = (t: Target, alpha: number, blend: boolean, set = pl) => {
        if (!pass || !t.group) return;
        const u = nextSlot((f) => {
          f[0] = alpha;
        });
        pass.setPipeline(blend ? set.compBlend : set.compCopy);
        pass.setBindGroup(0, uniformGroup, [u]);
        pass.setBindGroup(1, t.group);
        pass.draw(3);
      };
      const drawMeshes = (
        d: GpuDrawing,
        d2c: Float32Array,
        tint: SceneEntry['tint'],
        mapKind = 0,
        map: Float32Array | null = null,
        /** The pass's target, for a skin's records drawn once per sample (design note 12 §10); null: no stencil. A
         *  skin is drawn in a pass of its own with the target's stencil, then the plain pass resumes. */
        target: Target | null = null,
        /** An effect's colour transform. */
        fx: DrawColour | null = null,
      ) => {
        if (!pass) return;
        const colour = fx ? unitColour(fx) : null;
        const stencil = target !== null && d.meshes.some((m) => m.once);
        let p: GPURenderPassEncoder = stencil ? stencilPass(target, false) : pass;
        if (!stencil) p.setPipeline(pl.mesh);
        for (const m of d.meshes) {
          if (stencil) {
            if (m.once) {
              // A record number is never reused without a clear: an earlier record's samples never stop a later one.
              if (target.ref >= 255) {
                p = stencilPass(target, true);
                target.ref = 0;
              }
              target.ref++;
              p.setPipeline(pl.meshOnce);
              p.setStencilReference(target.ref);
            } else p.setPipeline(pl.meshAny);
          }
          p.setBindGroup(1, d.slotGroup);
          const image = groupOf(m);
          p.setBindGroup(2, image ?? noImageGroup);
          const u = nextSlot((f) => {
            f.set(
              [
                d2c[0] ?? 0,
                d2c[1] ?? 0,
                d2c[2] ?? 0,
                0,
                d2c[3] ?? 0,
                d2c[4] ?? 0,
                d2c[5] ?? 0,
                0,
                d2c[6] ?? 0,
                d2c[7] ?? 0,
                d2c[8] ?? 1,
                0,
              ],
              0,
            );
            const g = m.d2u ?? [1, 0, 0, 1, 0, 0];
            f.set([g[0] ?? 1, g[1] ?? 0, 0, 0, g[2] ?? 0, g[3] ?? 1, 0, 0, g[4] ?? 0, g[5] ?? 0, 1, 0], 12);
            if (tint) f.set([tint[0] / 255, tint[1] / 255, tint[2] / 255, 1], 24);
            new Uint32Array(f.buffer, f.byteOffset + 28 * 4, 2).set([
              m.mode === 3 && !image ? 0 : m.mode,
              m.stopCount,
            ]);
            new Uint32Array(f.buffer, f.byteOffset + 31 * 4, 1).set([mapKind]);
            f.set(m.stopPos, 32);
            f.set(m.stopCol, 48);
            if (map) f.set(map, 112);
            new Uint32Array(f.buffer, f.byteOffset + 124 * 4, 2).set([m.gradRest, m.image?.tile ? 1 : 0]);
            if (colour) {
              f[30] = 1;
              [...colour.mult, ...colour.add].forEach((v, i) => {
                f[[3, 7, 11, 15, 19, 23, 126, 127][i] ?? 127] = v;
              });
            }
          });
          p.setBindGroup(0, uniformGroup, [u]);
          p.setVertexBuffer(0, m.vbo);
          p.setVertexBuffer(1, m.def?.buf ?? m.vbo, m.def?.offset ?? 0);
          p.setIndexBuffer(m.ibo, 'uint32');
          p.drawIndexed(m.count);
        }
        if (stencil) begin(target.attachment('load'));
      };
      const picture = () => {
        port = [W, H];
        begin(scene.attachment('load'));
      };
      const scopeDevice = scopes.on({
        begin(at, w, h) {
          port = [w, h];
          return begin(at);
        },
        pass: () => pass,
        uniforms(p, fill) {
          const u = nextSlot(fill);
          p.setBindGroup(0, uniformGroup, [u]);
        },
        picture,
        samples,
      });
      const stack = plan ? new ScopeStack<GpuScopeImage>(scopeDevice, plan) : null;
      /** Where drawings go now: the innermost scope's image, or the picture (null). */
      const region = (): Region | null => stack?.region() ?? null;
      /** Its clip space holds the view in the middle. */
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
      // Consecutive drawings at the same reduced opacity share one offscreen pass and one composite (SI-139). Inside a
      // scope every drawing goes through the group, which has the samples and the stencil that a scope's image has not.
      let groupAlpha: number | null = null;
      const flushGroup = () => {
        if (groupAlpha === null) return;
        const alpha = groupAlpha;
        groupAlpha = null;
        if (stack) stack.bind();
        else picture();
        if (group.resolve) scopeDevice.plain(group.resolve.createView(), alpha);
      };
      /** Opens the pass a drawing at `alpha` goes into. */
      const paintAt = (alpha: number): Target => {
        const r = region();
        if (alpha >= 1 && !r) {
          flushGroup();
          return scene;
        }
        if (groupAlpha !== alpha) {
          flushGroup();
          port = [r?.w ?? W, r?.h ?? H];
          begin(group.attachment('clear'));
          groupAlpha = alpha;
        }
        return group;
      };
      const ops: LayerOps = {
        background(c) {
          const a = c[3] / 255;
          begin(scene.attachment('clear', [(c[0] / 255) * a, (c[1] / 255) * a, (c[2] / 255) * a, a]));
        },
        grid() {
          flushGroup();
          viewTris(gridData, gridAt);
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
          const p = pass;
          if (!p) return;
          const r = region();
          const of = { toDevice, camera, region: r, size: [r?.w ?? W, r?.h ?? H] as [number, number] };
          const uniforms = () => {
            p.setBindGroup(0, uniformGroup, [
              nextSlot((f) => {
                f.set(block);
              }),
            ]);
          };
          if (packSky(block, d, of)) swarm.sky(p, samples, uniforms);
          if (!sheet) return;
          packParticles(block, d, heldMove(d, matrices, input), of, sheet);
          swarm.draw(p, samples, shown.stamp, shown.sprites, uniforms);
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
          const p = pass;
          if (!m || !p) return;
          still.draw(p, samples, m, (fill) => {
            p.setBindGroup(0, uniformGroup, [nextSlot(fill)]);
          });
        },
        endStatic() {
          flushGroup();
          pass?.end();
          pass = null;
          port = [W, H];
        },
        overlay() {
          const current = context.getCurrentTexture().createView();
          begin(
            overlaySamples > 1 && canvasMsaa
              ? {
                  view: canvasMsaa.createView(),
                  resolveTarget: current,
                  loadOp: 'clear',
                  storeOp: 'store',
                  clearValue: [0, 0, 0, 1],
                }
              : { view: current, loadOp: 'clear', storeOp: 'store', clearValue: [0, 0, 0, 1] },
          );
          const po = pipelines(overlaySamples);
          composite(scene, 1, false, po);
          anchoredTris(po);
          viewTris(overlayData, overlayAt, po);
          if (mv) composite(movingTarget, 1, true, po);
          viewTris(gestureData, gestureAt, po);
        },
      };
      // The moving part (F-40 step 3): drawn into its own target only when it changed (a drag's frame changes its
      // transform alone, nothing written), before the frame's other passes.
      if (mv && movingData) {
        movingTarget.samples = mv.smooth ? SAMPLES : 1;
        const m = mv.transform.join(',');
        const same =
          movingDrawn?.tris === mv.tris &&
          movingDrawn.m === m &&
          movingDrawn.w === W &&
          movingDrawn.h === H &&
          movingDrawn.samples === movingTarget.samples;
        movingTarget.ensure(W, H);
        if (!same) {
          begin(movingTarget.attachment('clear'));
          viewTris(movingData, movingAt, pipelines(movingTarget.samples), mv.transform);
          (pass as GPURenderPassEncoder | null)?.end();
          pass = null;
          movingDrawn = { tris: mv.tris, m, w: W, h: H, samples: movingTarget.samples };
        }
      } else {
        movingDrawn = null;
      }
      if (redraw) {
        counters.staticRedraws++;
        counters.drawn = 0;
      } else counters.staticReuses++;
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
              inkAt,
              pl,
              [a, b, c, d, e + r.margin[0] * px, f + r.margin[1] * py],
              [r.w * px, r.h * py],
              how.colour,
              target,
            );
          }),
        input,
      );
      (pass as GPURenderPassEncoder | null)?.end();
      device.queue.writeBuffer(uniforms, 0, staging, 0, (slot * DRAW_STRIDE) / 4);
      for (const b of outgrown) device.queue.writeBuffer(b, 0, staging, 0, b.size / 4);
      device.queue.submit([encoder.finish()]);
      for (const b of outgrown) b.destroy();
    },
    stats(): BackendStats {
      let residentBytes =
        scene.bytes() + group.bytes() + movingTarget.bytes() + scopes.bytes() + swarm.bytes() + still.bytes();
      for (const d of drawings.values()) residentBytes += d.bytes;
      for (const i of images.values()) residentBytes += i.bytes;
      return { kind: 'webgpu', residentBytes, residentDrawings: drawings.size, ...counters, lastError };
    },
    destroy() {
      for (const id of [...drawings.keys()]) drop(id);
      for (const i of images.values()) i.tex.destroy();
      images.clear();
      noImage.destroy();
      scene.destroy();
      group.destroy();
      scopes.release();
      still.destroy();
      swarm.destroy();
      movingTarget.destroy();
      canvasMsaa?.destroy();
      uniforms.destroy();
      viewBuffer.destroy();
      device.destroy();
    },
  };
}
