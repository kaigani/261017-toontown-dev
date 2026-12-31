// The final renderer's picture of a view on WebGPU (M7 C7.2b, design note M7-design-effects-window.md §7.4): as
// `webgl2Picture.ts`.

import type { EffectPicture } from './effectFallback';
import type { Affine } from './geometry';

const WGSL = /* wgsl */ `
// The map from device pixels to the picture's: x' = m.x x + m.z y + t.x, y' = m.y x + m.w y + t.y.
struct P { m: vec4f, t: vec4f };
@group(0) @binding(0) var<uniform> u: P;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smoothly: sampler;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), 0.0, 1.0);
}
@fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let at = vec2f(dot(u.m.xz, p.xy), dot(u.m.yw, p.xy)) + u.t.xy;
  let size = vec2f(textureDimensions(tex));
  let inside = all(at >= vec2f(0.0)) && all(at <= size);
  return select(vec4f(0.0), textureSampleLevel(tex, smoothly, at / size, 0.0), inside);
}`;

export interface GpuPicture {
  set(p: EffectPicture | null): void;
  /** Draws it in the open pass; `uniforms` writes and binds group 0. */
  draw(
    pass: GPURenderPassEncoder,
    samples: number,
    m: Affine,
    uniforms: (fill: (f: Float32Array) => void) => void,
  ): void;
  bytes(): number;
  destroy(): void;
}

export function createGpuPicture(
  device: GPUDevice,
  format: GPUTextureFormat,
  uniformLayout: GPUBindGroupLayout,
  blend: GPUBlendState,
): GpuPicture {
  let made: { module: GPUShaderModule; images: GPUBindGroupLayout; sampler: GPUSampler } | null = null;
  const parts = () =>
    (made ??= {
      module: device.createShaderModule({ code: WGSL }),
      images: device.createBindGroupLayout({
        entries: [
          { binding: 0, visibility: GPUShaderStage.FRAGMENT, texture: { sampleType: 'float' } },
          { binding: 1, visibility: GPUShaderStage.FRAGMENT, sampler: { type: 'filtering' } },
        ],
      }),
      sampler: device.createSampler({ magFilter: 'linear', minFilter: 'linear' }),
    });
  const pipelines = new Map<number, GPURenderPipeline>();
  const pipeline = (count: number): GPURenderPipeline => {
    const known = pipelines.get(count);
    if (known) return known;
    const { module, images } = parts();
    const p = device.createRenderPipeline({
      layout: device.createPipelineLayout({ bindGroupLayouts: [uniformLayout, images] }),
      vertex: { module, entryPoint: 'vs' },
      fragment: { module, entryPoint: 'fs', targets: [{ format, blend }] },
      multisample: { count },
    });
    pipelines.set(count, p);
    return p;
  };
  let shown: { of: EffectPicture; tex: GPUTexture; group: GPUBindGroup } | null = null;
  return {
    set(p) {
      if (shown?.of === p) return;
      shown?.tex.destroy();
      shown = null;
      if (!p) return;
      const { images, sampler } = parts();
      const tex = device.createTexture({
        size: [p.width, p.height],
        format: 'rgba8unorm',
        usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
      });
      device.queue.writeTexture(
        { texture: tex },
        p.rgba as Uint8Array<ArrayBuffer>,
        { bytesPerRow: p.width * 4 },
        [p.width, p.height],
      );
      const group = device.createBindGroup({
        layout: images,
        entries: [
          { binding: 0, resource: tex.createView() },
          { binding: 1, resource: sampler },
        ],
      });
      shown = { of: p, tex, group };
    },
    draw(pass, samples, m, uniforms) {
      if (!shown) return;
      pass.setPipeline(pipeline(samples));
      uniforms((f) => {
        f.set(m, 0);
      });
      pass.setBindGroup(1, shown.group);
      pass.draw(3);
    },
    bytes: () => (shown ? shown.of.width * shown.of.height * 4 : 0),
    destroy() {
      shown?.tex.destroy();
      shown = null;
    },
  };
}
