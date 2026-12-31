// The WebGPU side of the scopes (M7 C7.2b, design note M7-design-effects-window.md §7.3): as `webgl2Scopes.ts`, with
// rows that go down.

import { MAX_READS, type BlurPass, type Region, type ScopeDevice, type ScopeOp } from './scopes';
import { unitColour } from './webgl2Scopes';

/** `c × mult + add` on a straight colour, 0-1; nothing at alpha 0. Shared with the mesh shader. */
export const FX_WGSL = /* wgsl */ `
fn fx(c: vec4f, mult: vec4f, add: vec4f) -> vec4f {
  return select(c, clamp(c * mult + add, vec4f(0.0), vec4f(1.0)), c.a > 0.0);
}`;

const SCOPE_WGSL = /* wgsl */ `
struct S {
  // x, y: the shift; z: the scale; w: an image's alpha factor, or the silhouette's opacity.
  place: vec4f,
  mult: vec4f,
  add: vec4f,
  rgb: vec4f,
  // x: the operation or the pass; y: inverted; z: the reads on each side.
  kind: vec4u,
  // x, y: one step; z: the weight of the outermost reads.
  step: vec4f,
};
@group(0) @binding(0) var<uniform> s: S;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;
@group(1) @binding(2) var mask: texture_2d<f32>;
${FX_WGSL}
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), 0.0, 1.0);
}
fn read(at: vec2f) -> vec4f {
  return textureSampleLevel(tex, smoothly, at / vec2f(textureDimensions(tex)), 0.0);
}
@fragment fn over(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let at = p.xy + s.place.xy;
  let c = read(at * s.place.z);
  if (s.kind.x == 1u) {
    let m = textureLoad(mask, vec2i(at), 0).a;
    return c * select(m, 1.0 - m, s.kind.y == 1u);
  }
  if (s.kind.x == 2u) {
    if (c.a <= 0.0) { return c; }
    let t = fx(vec4f(min(c.rgb / c.a, vec3f(1.0)), c.a), s.mult, s.add);
    return vec4f(t.rgb * t.a, t.a);
  }
  if (s.kind.x == 3u) {
    let a = c.a * s.place.w;
    return vec4f(s.rgb.rgb * a, a);
  }
  return c * s.place.w;
}
@fragment fn blur(@builtin(position) p: vec4f) -> @location(0) vec4f {
  if (s.kind.x == 0u) { return read(2.0 * p.xy); }
  let reach = i32(s.kind.z);
  let end = s.step.z;
  var sum = read(p.xy);
  var weight = 1.0;
  if (s.kind.x == 1u) {
    // Two whole pixels a read, at the edge between them.
    for (var i = 1; i <= min(reach, ${String(MAX_READS)}); i += 2) {
      let two = select(1.0, 2.0, i < reach);
      let d = s.step.xy * (f32(i) + (two - 1.0) * 0.5);
      sum += two * (read(p.xy + d) + read(p.xy - d));
      weight += 2.0 * two;
    }
    let e = s.step.xy * f32(reach + 1);
    sum += end * (read(p.xy + e) + read(p.xy - e));
    weight += 2.0 * end;
  } else {
    for (var i = 1; i <= min(reach, 1024); i++) {
      let w = select(1.0, end, i == reach);
      let d = s.step.xy * f32(i);
      sum += w * (read(p.xy + d) + read(p.xy - d));
      weight += 2.0 * w;
    }
  }
  return sum / weight;
}`;

export interface GpuScopeImage {
  tex: GPUTexture;
  view: GPUTextureView;
  /** Not drawn into since it was taken: the next pass on it clears it. */
  clear: boolean;
}

/** What a frame gives the scopes. */
export interface ScopeFrame {
  /** Ends the open pass and begins one on `a`, `w` × `h` pixels of it. */
  begin(a: GPURenderPassColorAttachment, w: number, h: number): GPURenderPassEncoder;
  /** The open pass. */
  pass(): GPURenderPassEncoder | null;
  /** Writes one draw's uniforms and sets them as group 0. */
  uniforms(pass: GPURenderPassEncoder, fill: (f: Float32Array) => void): void;
  /** Begins a pass on the picture itself. */
  picture(): void;
  /** The picture's samples. */
  samples: number;
}

export interface GpuScopes {
  prepare(width: number, height: number): void;
  /** Makes images until there are `count`. */
  reserve(count: number): void;
  /** Whether `count` images of this size are there. */
  holds(width: number, height: number, count: number): boolean;
  /** The size of the images that are there; nothing: 0 x 0. */
  held(): [number, number];
  on(frame: ScopeFrame): ScopeDevice<GpuScopeImage> & { plain(view: GPUTextureView, alpha: number): void };
  bytes(): number;
  release(): void;
}

export function createGpuScopes(
  device: GPUDevice,
  format: GPUTextureFormat,
  uniformLayout: GPUBindGroupLayout,
  blend: GPUBlendState,
  noMask: GPUTexture,
): GpuScopes {
  const module = device.createShaderModule({ code: SCOPE_WGSL });
  const images = device.createBindGroupLayout({
    entries: [
      { binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float' } },
      { binding: 1, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'filtering' } },
      { binding: 2, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float' } },
    ],
  });
  const layout = device.createPipelineLayout({ bindGroupLayouts: [uniformLayout, images] });
  const pipeline = (entryPoint: 'over' | 'blur', count: number) =>
    device.createRenderPipeline({
      layout,
      vertex: { module, entryPoint: 'vs' },
      fragment: { module, entryPoint, targets: [entryPoint === 'over' ? { format, blend } : { format }] },
      multisample: { count },
    });
  let blurPipeline: GPURenderPipeline | null = null;
  const over = new Map<number, GPURenderPipeline>();
  const overAt = (count: number) => {
    const known = over.get(count) ?? pipeline('over', count);
    over.set(count, known);
    return known;
  };
  const sampler = device.createSampler({ magFilter: 'linear', minFilter: 'linear' });
  const noMaskView = noMask.createView();
  const all: GpuScopeImage[] = [];
  let free: GpuScopeImage[] = [];
  let size: [number, number] = [0, 0];
  const release = () => {
    for (const i of all) i.tex.destroy();
    all.length = 0;
    free = [];
  };
  const make = (): GpuScopeImage => {
    const tex = device.createTexture({
      size,
      format,
      usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
    });
    const image = { tex, view: tex.createView(), clear: true };
    all.push(image);
    return image;
  };
  const take = (): GpuScopeImage => {
    const image = free.pop() ?? make();
    image.clear = true;
    return image;
  };
  const attachment = (i: GpuScopeImage, clear: boolean): GPURenderPassColorAttachment => ({
    view: i.view,
    loadOp: clear ? 'clear' : 'load',
    storeOp: 'store',
    clearValue: [0, 0, 0, 0],
  });
  return {
    prepare(width, height) {
      if (size[0] === width && size[1] === height) return;
      release();
      size = [width, height];
    },
    reserve(count) {
      while (all.length < count) free.push(make());
    },
    held: () => (all.length > 0 ? size : [0, 0]),
    holds: (width, height, count) => size[0] === width && size[1] === height && all.length >= count,
    on(frame) {
      let samples = frame.samples;
      const full = (pass: GPURenderPassEncoder, from: GPUTextureView, mask: GPUTextureView) => {
        pass.setBindGroup(
          1,
          device.createBindGroup({
            layout: images,
            entries: [
              { binding: 0, resource: from },
              { binding: 1, resource: sampler },
              { binding: 2, resource: mask },
            ],
          }),
        );
        pass.draw(3);
      };
      const draw = (
        from: GPUTextureView,
        op: ScopeOp<GpuScopeImage>,
        shift: [number, number],
        scale: number,
        alpha: number,
      ) => {
        const pass = frame.pass();
        if (!pass) return;
        pass.setPipeline(overAt(samples));
        frame.uniforms(pass, (f) => {
          f.set([shift[0], shift[1], scale, op.kind === 'silhouette' ? op.opacity : alpha], 0);
          if (op.kind === 'flatten') {
            const c = unitColour(op.colour);
            f.set(c.mult, 4);
            f.set(c.add, 8);
          }
          if (op.kind === 'silhouette')
            f.set(
              op.rgb.map((v) => v / 255),
              12,
            );
          const kind = op.kind === 'clip' ? 1 : op.kind === 'flatten' ? 2 : op.kind === 'silhouette' ? 3 : 0;
          new Uint32Array(f.buffer, f.byteOffset + 64, 2).set([
            kind,
            op.kind === 'clip' && op.inverted ? 1 : 0,
          ]);
        });
        full(pass, from, op.kind === 'clip' ? op.mask.view : noMaskView);
      };
      const blurPass = (from: GpuScopeImage, to: GpuScopeImage, p: BlurPass, w: number, h: number) => {
        const pass = frame.begin(attachment(to, true), w, h);
        to.clear = false;
        pass.setPipeline((blurPipeline ??= pipeline('blur', 1)));
        frame.uniforms(pass, (f) => {
          const u = new Uint32Array(f.buffer, f.byteOffset + 64, 4);
          if (p.kind === 'box') {
            u.set([1, 0, p.core]);
            f.set([p.axis === 0 ? 1 : 0, p.axis === 1 ? 1 : 0, p.end], 20);
          } else if (p.kind === 'line') {
            u.set([2, 0, p.reach]);
            f.set([p.dx, p.dy, p.end], 20);
          }
        });
        full(pass, from.view, noMaskView);
      };
      return {
        take,
        give(image) {
          free.push(image);
        },
        target(image: GpuScopeImage | null, region: Region | null) {
          if (image && region) {
            frame.begin(attachment(image, image.clear), region.w, region.h);
            image.clear = false;
            samples = 1;
          } else {
            frame.picture();
            samples = frame.samples;
          }
        },
        blur(image, region, plan) {
          let from = image;
          let to = take();
          let [w, h] = [region.w, region.h];
          for (const p of plan.passes) {
            if (p.kind === 'reduce') [w, h] = [Math.ceil(w / 2), Math.ceil(h / 2)];
            blurPass(from, to, p, w, h);
            [from, to] = [to, from];
          }
          free.push(to);
          return from;
        },
        over(image, op, shift, halvings) {
          draw(image.view, op, shift, 1 / 2 ** halvings, 1);
        },
        plain(view, alpha) {
          draw(view, { kind: 'plain' }, [0, 0], 1, alpha);
        },
      };
    },
    bytes: () => all.length * size[0] * size[1] * 4,
    release,
  };
}
