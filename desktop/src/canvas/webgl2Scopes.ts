// The WebGL2 side of the scopes (M7 C7.2b, design note M7-design-effects-window.md §7.3): the images the drawings under
// an effect go into, a blur's passes, and an image drawn through its effect onto what is below it. `scopes.ts` decides
// sizes, passes and order; the arithmetic is the final renderer's (crates/render/src/scope.rs).

import { MAX_READS, type BlurPass, type Region, type ScopeDevice, type ScopeOp } from './scopes';
import type { DrawColour } from './sceneDraws';

const FULL_VS = `#version 300 es
void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }`;

/** `c × mult + add` on a straight colour, 0-1; nothing at alpha 0. Shared with the mesh shader. */
export const FX_GLSL = `
vec4 fx(vec4 c, vec4 mult, vec4 add) {
  return c.a > 0.0 ? clamp(c * mult + add, 0.0, 1.0) : c;
}`;

const OVER_FS = `#version 300 es
precision highp float;
uniform sampler2D u_tex;
uniform sampler2D u_mask;
uniform vec2 u_shift;
uniform float u_scale;
uniform int u_op;
uniform int u_inverted;
// An image's own alpha factor (plain), or the silhouette's opacity.
uniform float u_alpha;
uniform vec3 u_rgb;
uniform vec4 u_mult;
uniform vec4 u_add;
out vec4 o;
${FX_GLSL}
void main() {
  vec2 at = gl_FragCoord.xy + u_shift;
  vec4 c = textureLod(u_tex, at * u_scale / vec2(textureSize(u_tex, 0)), 0.0);
  if (u_op == 1) {
    float m = texelFetch(u_mask, ivec2(at), 0).a;
    o = c * (u_inverted == 1 ? 1.0 - m : m);
  } else if (u_op == 2) {
    vec4 s = fx(c.a > 0.0 ? vec4(min(c.rgb / c.a, vec3(1.0)), c.a) : c, u_mult, u_add);
    o = c.a > 0.0 ? vec4(s.rgb * s.a, s.a) : c;
  } else if (u_op == 3) {
    float a = c.a * u_alpha;
    o = vec4(u_rgb * a, a);
  } else {
    o = c * u_alpha;
  }
}`;

const BLUR_FS = `#version 300 es
precision highp float;
uniform sampler2D u_tex;
// 0: at half size. 1: a box along u_step. 2: samples along u_step.
uniform int u_kind;
uniform vec2 u_step;
uniform int u_reach;
uniform float u_end;
out vec4 o;
void main() {
  vec2 size = vec2(textureSize(u_tex, 0));
  if (u_kind == 0) {
    o = textureLod(u_tex, 2.0 * gl_FragCoord.xy / size, 0.0);
    return;
  }
  vec2 at = gl_FragCoord.xy;
  vec4 sum = textureLod(u_tex, at / size, 0.0);
  float weight = 1.0;
  if (u_kind == 1) {
    // Two whole pixels a read, at the edge between them.
    for (int i = 1; i <= ${String(MAX_READS)}; i += 2) {
      if (i > u_reach) break;
      float two = i < u_reach ? 2.0 : 1.0;
      vec2 d = u_step * (float(i) + (two - 1.0) * 0.5);
      sum += two * (textureLod(u_tex, (at + d) / size, 0.0) + textureLod(u_tex, (at - d) / size, 0.0));
      weight += 2.0 * two;
    }
    vec2 e = u_step * float(u_reach + 1);
    sum += u_end * (textureLod(u_tex, (at + e) / size, 0.0) + textureLod(u_tex, (at - e) / size, 0.0));
    weight += 2.0 * u_end;
  } else {
    for (int i = 1; i <= 1024; i++) {
      if (i > u_reach) break;
      float w = i == u_reach ? u_end : 1.0;
      vec2 d = u_step * float(i);
      sum += w * (textureLod(u_tex, (at + d) / size, 0.0) + textureLod(u_tex, (at - d) / size, 0.0));
      weight += 2.0 * w;
    }
  }
  o = sum / weight;
}`;

export interface ScopeImage {
  tex: WebGLTexture;
  fb: WebGLFramebuffer;
}

export interface GlScopes extends ScopeDevice<ScopeImage> {
  /** Gives the images their size; those of another size are dropped. */
  prepare(width: number, height: number): void;
  /** Makes images until there are `count`. */
  reserve(count: number): void;
  /** Whether `count` images of this size are there. */
  holds(width: number, height: number, count: number): boolean;
  /** The size of the images that are there; nothing: 0 x 0. */
  held(): [number, number];
  /** Draws any image of the same size as the target's region over the target, at `alpha`. */
  plain(tex: WebGLTexture, alpha: number): void;
  bytes(): number;
  /** Drops the images: the scene has no scopes. */
  release(): void;
  destroy(): void;
}

/** A transform's two vectors on the 0-1 scale. */
export const unitColour = (c: DrawColour): { mult: number[]; add: number[] } => ({
  mult: c.mult,
  add: c.add.map((v) => v / 255),
});

export function createGlScopes(
  gl: WebGL2RenderingContext,
  program: (vs: string, fs: string) => WebGLProgram,
  /** Binds where the picture is drawn: the scene's target. */
  bindPicture: () => void,
): GlScopes {
  const over = program(FULL_VS, OVER_FS);
  const blur = program(FULL_VS, BLUR_FS);
  const at = (p: WebGLProgram, name: string) => gl.getUniformLocation(p, name);
  const ou = {
    tex: at(over, 'u_tex'),
    mask: at(over, 'u_mask'),
    shift: at(over, 'u_shift'),
    scale: at(over, 'u_scale'),
    op: at(over, 'u_op'),
    inverted: at(over, 'u_inverted'),
    alpha: at(over, 'u_alpha'),
    rgb: at(over, 'u_rgb'),
    mult: at(over, 'u_mult'),
    add: at(over, 'u_add'),
  };
  const bu = {
    tex: at(blur, 'u_tex'),
    kind: at(blur, 'u_kind'),
    step: at(blur, 'u_step'),
    reach: at(blur, 'u_reach'),
    end: at(blur, 'u_end'),
  };
  const vao = gl.createVertexArray();
  const all: ScopeImage[] = [];
  let free: ScopeImage[] = [];
  let size: [number, number] = [0, 0];
  const release = () => {
    for (const i of all) {
      gl.deleteTexture(i.tex);
      gl.deleteFramebuffer(i.fb);
    }
    all.length = 0;
    free = [];
  };
  const make = (): ScopeImage => {
    const tex = gl.createTexture();
    const fb = gl.createFramebuffer();
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, size[0], size[1], 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    const image = { tex, fb };
    all.push(image);
    return image;
  };
  const bind = (image: ScopeImage, w: number, h: number) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, image.fb);
    gl.viewport(0, 0, w, h);
  };
  const take = () => {
    const image = free.pop() ?? make();
    bind(image, size[0], size[1]);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    return image;
  };
  const full = (tex: WebGLTexture) => {
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.bindVertexArray(vao);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(null);
  };
  const draw = (
    tex: WebGLTexture,
    op: ScopeOp<ScopeImage>,
    shift: [number, number],
    scale: number,
    alpha: number,
  ) => {
    gl.useProgram(over);
    gl.uniform1i(ou.tex, 0);
    gl.uniform1i(ou.mask, 2);
    gl.uniform2f(ou.shift, shift[0], shift[1]);
    gl.uniform1f(ou.scale, scale);
    gl.uniform1i(
      ou.op,
      op.kind === 'clip' ? 1 : op.kind === 'flatten' ? 2 : op.kind === 'silhouette' ? 3 : 0,
    );
    gl.uniform1f(ou.alpha, op.kind === 'silhouette' ? op.opacity : alpha);
    if (op.kind === 'clip') {
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, op.mask.tex);
      gl.uniform1i(ou.inverted, op.inverted ? 1 : 0);
    } else if (op.kind === 'flatten') {
      const c = unitColour(op.colour);
      gl.uniform4fv(ou.mult, c.mult);
      gl.uniform4fv(ou.add, c.add);
    } else if (op.kind === 'silhouette') {
      gl.uniform3f(ou.rgb, op.rgb[0] / 255, op.rgb[1] / 255, op.rgb[2] / 255);
    }
    full(tex);
    if (op.kind === 'clip') {
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, null);
      gl.activeTexture(gl.TEXTURE0);
    }
  };
  const pass = (p: BlurPass) => {
    gl.useProgram(blur);
    gl.uniform1i(bu.tex, 0);
    gl.uniform1i(bu.kind, p.kind === 'reduce' ? 0 : p.kind === 'box' ? 1 : 2);
    if (p.kind === 'box') {
      gl.uniform2f(bu.step, p.axis === 0 ? 1 : 0, p.axis === 1 ? 1 : 0);
      gl.uniform1i(bu.reach, p.core);
      gl.uniform1f(bu.end, p.end);
    } else if (p.kind === 'line') {
      // Framebuffer rows go up.
      gl.uniform2f(bu.step, p.dx, -p.dy);
      gl.uniform1i(bu.reach, p.reach);
      gl.uniform1f(bu.end, p.end);
    }
  };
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
    take,
    give(image) {
      free.push(image);
    },
    target(image: ScopeImage | null, region: Region | null) {
      if (image && region) bind(image, region.w, region.h);
      else bindPicture();
    },
    blur(image, region, plan) {
      let from = image;
      let to = take();
      let [w, h] = [region.w, region.h];
      gl.disable(gl.BLEND);
      for (const p of plan.passes) {
        if (p.kind === 'reduce') [w, h] = [Math.ceil(w / 2), Math.ceil(h / 2)];
        pass(p);
        bind(to, w, h);
        full(from.tex);
        [from, to] = [to, from];
      }
      gl.enable(gl.BLEND);
      free.push(to);
      return from;
    },
    over(image, op, shift, halvings) {
      draw(image.tex, op, shift, 1 / 2 ** halvings, 1);
    },
    plain(tex, alpha) {
      draw(tex, { kind: 'plain' }, [0, 0], 1, alpha);
    },
    bytes: () => all.length * size[0] * size[1] * 4,
    release,
    destroy() {
      release();
      gl.deleteProgram(over);
      gl.deleteProgram(blur);
      gl.deleteVertexArray(vao);
    },
  };
}
