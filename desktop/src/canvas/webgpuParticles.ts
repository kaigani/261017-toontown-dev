// Particle blocks on WebGPU (M7 C7.3b, design note M7-design-particles-window.md §4): as `webgl2Particles.ts`.

import { CELLS_WIDTH, MARGIN, packCells, PARTICLE_FLOATS, REACH_PX, REACH_TEXELS } from './particleDraw';
import {
  PLACE_BYTES,
  sheetBytes,
  sheetSize,
  type BlockPlaces,
  type SheetSize,
  type SpriteSheet,
} from './particles';
import { FX_WGSL } from './webgpuScopes';

const WGSL = /* wgsl */ `
struct U { v: array<vec4f, ${String(PARTICLE_FLOATS / 4)}> };
${FX_WGSL}
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var pixels: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;
@group(1) @binding(2) var cells: texture_2d<f32>;
struct Place { @location(0) m: vec4f, @location(1) at: vec3f, @location(2) which: vec2u };
struct VOut {
  @builtin(position) pos: vec4f,
  @location(0) at: vec2f,
  // Texels a device pixel, as the two columns; the halving that is read; the opacity.
  @location(1) @interpolate(flat) step: vec4f,
  @location(2) @interpolate(flat) level: f32,
  @location(3) @interpolate(flat) alpha: f32,
  @location(4) @interpolate(flat) within: vec4f,
};
@vertex fn vs(@builtin(vertex_index) i: u32, p: Place) -> VOut {
  let held = mat2x2f(u.v[0].xy, u.v[0].zw);
  let view = mat2x2f(u.v[2].xy, u.v[2].zw);
  let l = view * held * mat2x2f(p.m.xy, p.m.zw);
  let at = view * (held * (p.at.xy - u.v[1].zw) + u.v[1].zw + p.at.z * u.v[1].xy) + u.v[3].xy;
  let det = l[0].x * l[1].y - l[1].x * l[0].y;
  let cell = p.which.x * 2u;
  let c = vec2u(cell % ${String(CELLS_WIDTH)}u, cell / ${String(CELLS_WIDTH)}u);
  let rect = textureLoad(cells, c, 0);
  let origin = textureLoad(cells, c + vec2u(1u, 0u), 0).xy;
  var o: VOut;
  o.pos = vec4f(2.0, 2.0, 2.0, 1.0);
  if (abs(det) < 1e-12 || rect.z == 0.0) { return o; }
  // The longest way a unit of the sprite goes on the screen.
  let q = 0.5 * (dot(l[0], l[0]) + dot(l[1], l[1]));
  let longest = sqrt(q + sqrt(max(q * q - det * det, 0.0)));
  o.level = clamp(floor(log2(u.v[6].x / longest * 0.5)), 0.0, u.v[6].y);
  o.step = vec4f(l[1].y, -l[0].y, -l[1].x, l[0].x) * (u.v[6].x / det);
  o.alpha = f32(p.which.y) / 65535.0;
  let texel = exp2(o.level);
  o.within = vec4f(rect.xy + 0.5 * texel, rect.xy + rect.zw - 0.5 * texel);
  // A quad ends where nothing of its sprite is left, for a pixel that its border only touches too: past the margin the
  // reads stay in the cell.
  let out_by = ${String(REACH_PX)} * u.v[6].x / abs(det) * vec2f(length(l[1]), length(l[0])) + ${String(REACH_TEXELS)} * texel;
  let edge = ${String(MARGIN)}.0 - min(out_by, vec2f(65536.0));
  let corner = vec2f(f32(i & 1u), f32(i >> 1u));
  o.at = mix(rect.xy + edge, rect.xy + rect.zw - edge, corner);
  let d = at + l * ((o.at - origin) / u.v[6].x);
  o.pos = vec4f(d.x / u.v[3].z * 2.0 - 1.0, 1.0 - d.y / u.v[3].w * 2.0, 0.0, 1.0);
  return o;
}
fn sheet(i: VOut, by: vec2f) -> vec4f {
  let at = clamp(i.at + i.step.xy * by.x + i.step.zw * by.y, i.within.xy, i.within.zw);
  return textureSampleLevel(pixels, smoothly, at / u.v[6].zw, i.level);
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
  var c = 0.25 * (sheet(i, vec2f(-0.25)) + sheet(i, vec2f(0.25, -0.25)) + sheet(i, vec2f(-0.25, 0.25)) + sheet(i, vec2f(0.25)));
  if (u.v[7].x > 0.0 && c.a > 0.0) {
    let s = fx(vec4f(min(c.rgb / c.a, vec3f(1.0)), c.a), u.v[4], u.v[5]);
    c = vec4f(s.rgb * s.a, s.a);
  }
  return c * i.alpha;
}
@vertex fn vsSky(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), 0.0, 1.0);
}
// Device pixels to the camera's output pixels, its size; how far past it the sky goes.
@fragment fn fsSky(@builtin(position) d: vec4f) -> @location(0) vec4f {
  let p = mat2x2f(u.v[0].xy, u.v[0].zw) * d.xy + u.v[1].xy;
  if (any(p < vec2f(-u.v[2].x)) || any(p > u.v[1].zw + u.v[2].x)) { discard; }
  var c = mix(u.v[3], u.v[8], clamp(p.y / u.v[1].w, 0.0, 1.0));
  if (u.v[7].x > 0.0) { c = fx(c, u.v[4], u.v[5]); }
  return vec4f(c.rgb * c.a, c.a);
}`;

export interface GpuParticles {
  setPlaces: (stamp: string, places: BlockPlaces | null) => void;
  setSheet: (key: string, sheet: SpriteSheet | null) => void;
  sheet(key: string): SheetSize | undefined;
  has(stamp: string, key: string): boolean;
  /** Both in the open pass, which has `samples` and no stencil; `uniforms` writes and binds group 0. */
  draw(pass: GPURenderPassEncoder, samples: number, stamp: string, key: string, uniforms: () => void): void;
  sky(pass: GPURenderPassEncoder, samples: number, uniforms: () => void): void;
  bytes(): number;
  destroy(): void;
}

export function createGpuParticles(
  device: GPUDevice,
  format: GPUTextureFormat,
  uniformLayout: GPUBindGroupLayout,
  blend: GPUBlendState,
): GpuParticles {
  let made: { module: GPUShaderModule; images: GPUBindGroupLayout; sampler: GPUSampler } | null = null;
  const parts = () =>
    (made ??= {
      module: device.createShaderModule({ code: WGSL }),
      images: device.createBindGroupLayout({
        entries: [
          { binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float' } },
          { binding: 1, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'filtering' } },
          { binding: 2, visibility: GPUShaderStage.VERTEX, texture: { sampleType: 'unfilterable-float' } },
        ],
      }),
      sampler: device.createSampler({ magFilter: 'linear', minFilter: 'linear', mipmapFilter: 'nearest' }),
    });
  const pipelines = new Map<string, GPURenderPipeline>();
  const pipeline = (sky: boolean, count: number): GPURenderPipeline => {
    const key = `${String(sky)}${String(count)}`;
    const known = pipelines.get(key);
    if (known) return known;
    const { module, images } = parts();
    const p = device.createRenderPipeline({
      layout: device.createPipelineLayout({
        bindGroupLayouts: sky ? [uniformLayout] : [uniformLayout, images],
      }),
      vertex: sky
        ? { module, entryPoint: 'vsSky' }
        : {
            module,
            entryPoint: 'vs',
            buffers: [
              {
                arrayStride: PLACE_BYTES,
                stepMode: 'instance',
                attributes: [
                  { shaderLocation: 0, offset: 0, format: 'float32x4' },
                  { shaderLocation: 1, offset: 16, format: 'float32x3' },
                  { shaderLocation: 2, offset: 28, format: 'uint16x2' },
                ],
              },
            ],
          },
      fragment: { module, entryPoint: sky ? 'fsSky' : 'fs', targets: [{ format, blend }] },
      // A mirrored place turns its quad over: nothing is culled.
      primitive: { topology: sky ? 'triangle-list' : 'triangle-strip', cullMode: 'none' },
      multisample: { count },
    });
    pipelines.set(key, p);
    return p;
  };
  const places = new Map<string, { buf: GPUBuffer; count: number; bytes: number }>();
  const sheets = new Map<
    string,
    { of: SheetSize; tex: GPUTexture; cells: GPUTexture; group: GPUBindGroup; bytes: number }
  >();
  const dropPlaces = (stamp: string) => {
    places.get(stamp)?.buf.destroy();
    places.delete(stamp);
  };
  const dropSheet = (key: string) => {
    const s = sheets.get(key);
    s?.tex.destroy();
    s?.cells.destroy();
    sheets.delete(key);
  };
  const usage = GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST;
  return {
    setPlaces(stamp, p) {
      dropPlaces(stamp);
      if (!p) return;
      const size = Math.max(PLACE_BYTES, p.bytes.byteLength);
      const buf = device.createBuffer({ size, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
      if (p.count > 0) device.queue.writeBuffer(buf, 0, p.bytes as Uint8Array<ArrayBuffer>);
      places.set(stamp, { buf, count: p.count, bytes: size });
    },
    setSheet(key, s) {
      dropSheet(key);
      if (!s) return;
      const { images, sampler } = parts();
      const tex = device.createTexture({
        size: [s.width, s.height],
        format: 'rgba8unorm',
        mipLevelCount: s.levels.length,
        usage,
      });
      s.levels.forEach((level, mipLevel) => {
        const [w, h] = [s.width >> mipLevel, s.height >> mipLevel];
        device.queue.writeTexture(
          { texture: tex, mipLevel },
          level as Uint8Array<ArrayBuffer>,
          { bytesPerRow: w * 4 },
          [w, h],
        );
      });
      const { data, height } = packCells(s.cells);
      const cells = device.createTexture({ size: [CELLS_WIDTH, height], format: 'rgba32float', usage });
      device.queue.writeTexture(
        { texture: cells },
        data as Float32Array<ArrayBuffer>,
        { bytesPerRow: CELLS_WIDTH * 16 },
        [CELLS_WIDTH, height],
      );
      const group = device.createBindGroup({
        layout: images,
        entries: [
          { binding: 0, resource: tex.createView() },
          { binding: 1, resource: sampler },
          { binding: 2, resource: cells.createView() },
        ],
      });
      sheets.set(key, { of: sheetSize(s), tex, cells, group, bytes: sheetBytes(s) });
    },
    sheet: (key) => sheets.get(key)?.of,
    has: (stamp, key) => places.has(stamp) && sheets.has(key),
    draw(pass, samples, stamp, key, uniforms) {
      const [p, s] = [places.get(stamp), sheets.get(key)];
      if (!p || !s || p.count === 0) return;
      pass.setPipeline(pipeline(false, samples));
      uniforms();
      pass.setBindGroup(1, s.group);
      pass.setVertexBuffer(0, p.buf);
      pass.draw(4, p.count);
    },
    sky(pass, samples, uniforms) {
      pass.setPipeline(pipeline(true, samples));
      uniforms();
      pass.draw(3);
    },
    bytes() {
      let n = 0;
      for (const p of places.values()) n += p.bytes;
      for (const s of sheets.values()) n += s.bytes;
      return n;
    },
    destroy() {
      for (const stamp of [...places.keys()]) dropPlaces(stamp);
      for (const key of [...sheets.keys()]) dropSheet(key);
    },
  };
}
