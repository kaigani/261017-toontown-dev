// The final renderer's picture of a view on WebGL2 (M7 C7.2b, design note M7-design-effects-window.md §7.4): one
// textured draw in place of the kernel's tree, following the view's mapping since the picture was made.

import type { EffectPicture } from './effectFallback';
import { compose, invert, type Affine } from './geometry';

const VS = `#version 300 es
void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }`;

const FS = `#version 300 es
precision highp float;
uniform sampler2D u_tex;
// Device pixels, y down, to the picture's pixels.
uniform vec4 u_m;
uniform vec2 u_t;
uniform float u_height;
out vec4 o;
void main() {
  vec2 p = vec2(gl_FragCoord.x, u_height - gl_FragCoord.y);
  vec2 at = vec2(dot(u_m.xz, p), dot(u_m.yw, p)) + u_t;
  vec2 size = vec2(textureSize(u_tex, 0));
  bool inside = all(greaterThanEqual(at, vec2(0.0))) && all(lessThanEqual(at, size));
  o = inside ? textureLod(u_tex, at / size, 0.0) : vec4(0.0);
}`;

/** The map from the canvas's device pixels to the pixels of a picture made under `then`; null: it has no place. */
export function deviceToPicture(now: Affine, then: Affine): Affine | null {
  const back = invert(now);
  if (!back) return null;
  const m = compose(then, back);
  // The view has not moved: exactly one picture pixel a pixel, whatever the inverse's rounding.
  return m.every((v, i) => Math.abs(v - (i === 0 || i === 3 ? 1 : 0)) < 1e-6) ? [1, 0, 0, 1, 0, 0] : m;
}

export interface GlPicture {
  set(p: EffectPicture | null): void;
  /** Draws it over the bound target, `height` pixels high. */
  draw(m: Affine, height: number): void;
  bytes(): number;
  destroy(): void;
}

export function createGlPicture(
  gl: WebGL2RenderingContext,
  program: (vs: string, fs: string) => WebGLProgram,
): GlPicture {
  let prog: WebGLProgram | null = null;
  let shown: { of: EffectPicture; tex: WebGLTexture } | null = null;
  const vao = gl.createVertexArray();
  return {
    set(p) {
      if (shown?.of === p) return;
      if (shown) gl.deleteTexture(shown.tex);
      shown = null;
      if (!p) return;
      const tex = gl.createTexture();
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, p.width, p.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, p.rgba);
      for (const f of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER])
        gl.texParameteri(gl.TEXTURE_2D, f, gl.LINEAR);
      for (const w of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T])
        gl.texParameteri(gl.TEXTURE_2D, w, gl.CLAMP_TO_EDGE);
      shown = { of: p, tex };
    },
    draw(m, height) {
      if (!shown) return;
      prog ??= program(VS, FS);
      gl.useProgram(prog);
      gl.uniform1i(gl.getUniformLocation(prog, 'u_tex'), 0);
      gl.uniform4f(gl.getUniformLocation(prog, 'u_m'), m[0], m[1], m[2], m[3]);
      gl.uniform2f(gl.getUniformLocation(prog, 'u_t'), m[4], m[5]);
      gl.uniform1f(gl.getUniformLocation(prog, 'u_height'), height);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, shown.tex);
      gl.bindVertexArray(vao);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.bindVertexArray(null);
    },
    bytes: () => (shown ? shown.of.width * shown.of.height * 4 : 0),
    destroy() {
      if (shown) gl.deleteTexture(shown.tex);
      shown = null;
      if (prog) gl.deleteProgram(prog);
      gl.deleteVertexArray(vao);
    },
  };
}
