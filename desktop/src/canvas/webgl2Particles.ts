// Particle blocks on WebGL2 (M7 C7.3b, design note M7-design-particles-window.md §4): the sheets, the places, and one
// instanced call a block. `webgpuParticles.ts` is the same in the other language.

import {
  PLACE_BYTES,
  sheetBytes,
  sheetSize,
  type BlockPlaces,
  type SheetSize,
  type SpriteSheet,
} from './particles';
import { CELLS_WIDTH, MARGIN, PARTICLE_FLOATS, packCells, REACH_PX, REACH_TEXELS } from './particleDraw';
import { FX_GLSL } from './webgl2Scopes';

const VS = `#version 300 es
// The sprite's own space to the camera's output pixels, and how much nearer than the effect's origin it stands.
layout(location = 0) in vec4 a_m;
layout(location = 1) in vec3 a_at;
layout(location = 2) in uvec2 a_of;
uniform vec4 u[${String(PARTICLE_FLOATS / 4)}];
uniform highp sampler2D u_cells;
out vec2 v_at;
// Texels a device pixel, as the two columns; the halving that is read; the opacity.
flat out vec4 v_step;
flat out float v_level;
flat out float v_alpha;
flat out vec4 v_within;
void main() {
  mat2 move = mat2(u[0].xy, u[0].zw);
  mat2 view = mat2(u[2].xy, u[2].zw);
  mat2 l = view * move * mat2(a_m.xy, a_m.zw);
  vec2 at = view * (move * (a_at.xy - u[1].zw) + u[1].zw + a_at.z * u[1].xy) + u[3].xy;
  float det = l[0].x * l[1].y - l[1].x * l[0].y;
  int cell = int(a_of.x) * 2;
  ivec2 c = ivec2(cell % ${String(CELLS_WIDTH)}, cell / ${String(CELLS_WIDTH)});
  vec4 rect = texelFetch(u_cells, c, 0);
  vec2 origin = texelFetch(u_cells, c + ivec2(1, 0), 0).xy;
  v_at = vec2(0.0);
  v_step = vec4(0.0);
  v_level = 0.0;
  v_alpha = 0.0;
  v_within = vec4(0.0);
  gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
  if (abs(det) < 1e-12 || rect.z == 0.0) return;
  // The longest way a unit of the sprite goes on the screen.
  float q = 0.5 * (dot(l[0], l[0]) + dot(l[1], l[1]));
  float longest = sqrt(q + sqrt(max(q * q - det * det, 0.0)));
  v_level = clamp(floor(log2(u[6].x / longest * 0.5)), 0.0, u[6].y);
  v_step = vec4(l[1].y, -l[0].y, -l[1].x, l[0].x) * (u[6].x / det);
  v_alpha = float(a_of.y) / 65535.0;
  float texel = exp2(v_level);
  v_within = vec4(rect.xy + 0.5 * texel, rect.xy + rect.zw - 0.5 * texel);
  // A quad ends where nothing of its sprite is left, for a pixel that its border only touches too: past the margin the
  // reads stay in the cell.
  vec2 out_by = ${String(REACH_PX)} * u[6].x / abs(det) * vec2(length(l[1]), length(l[0])) + ${String(REACH_TEXELS)} * texel;
  vec2 edge = ${String(MARGIN)}.0 - min(out_by, 65536.0);
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  v_at = mix(rect.xy + edge, rect.xy + rect.zw - edge, corner);
  vec2 p = at + l * ((v_at - origin) / u[6].x);
  gl_Position = vec4(p.x / u[3].z * 2.0 - 1.0, 1.0 - p.y / u[3].w * 2.0, 0.0, 1.0);
}`;

const FS = `#version 300 es
precision highp float;
in vec2 v_at;
flat in vec4 v_step;
flat in float v_level;
flat in float v_alpha;
flat in vec4 v_within;
uniform vec4 u[${String(PARTICLE_FLOATS / 4)}];
uniform sampler2D u_sheet;
out vec4 o;
${FX_GLSL}
vec4 sheet(vec2 by) {
  vec2 at = clamp(v_at + v_step.xy * by.x + v_step.zw * by.y, v_within.xy, v_within.zw);
  return textureLod(u_sheet, at / u[6].zw, v_level);
}
void main() {
  vec4 c = 0.25 * (sheet(vec2(-0.25)) + sheet(vec2(0.25, -0.25)) + sheet(vec2(-0.25, 0.25)) + sheet(vec2(0.25)));
  if (u[7].x > 0.0 && c.a > 0.0) {
    vec4 s = fx(vec4(min(c.rgb / c.a, vec3(1.0)), c.a), u[4], u[5]);
    c = vec4(s.rgb * s.a, s.a);
  }
  o = c * v_alpha;
}`;

const SKY_VS = `#version 300 es
void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }`;

const SKY_FS = `#version 300 es
precision highp float;
// Device pixels to the camera's output pixels, its size; how far past it the sky goes, and the image's height.
uniform vec4 u[${String(PARTICLE_FLOATS / 4)}];
out vec4 o;
${FX_GLSL}
void main() {
  vec2 d = vec2(gl_FragCoord.x, u[2].y - gl_FragCoord.y);
  vec2 p = mat2(u[0].xy, u[0].zw) * d + u[1].xy;
  if (any(lessThan(p, vec2(-u[2].x))) || any(greaterThan(p, u[1].zw + u[2].x))) discard;
  vec4 c = mix(u[3], u[8], clamp(p.y / u[1].w, 0.0, 1.0));
  if (u[7].x > 0.0) c = fx(c, u[4], u[5]);
  o = vec4(c.rgb * c.a, c.a);
}`;

export interface GlParticles {
  setPlaces: (stamp: string, places: BlockPlaces | null) => void;
  setSheet: (key: string, sheet: SpriteSheet | null) => void;
  sheet(key: string): SheetSize | undefined;
  has(stamp: string, key: string): boolean;
  /** Both into the bound target; `u` is `packParticles`' and `packSky`'s. */
  draw(stamp: string, key: string, u: Float32Array): void;
  sky(u: Float32Array): void;
  bytes(): number;
  destroy(): void;
}

export function createGlParticles(
  gl: WebGL2RenderingContext,
  program: (vs: string, fs: string) => WebGLProgram,
): GlParticles {
  interface Made {
    prog: WebGLProgram;
    u: WebGLUniformLocation | null;
    sky: WebGLProgram;
    skyU: WebGLUniformLocation | null;
    skyVao: WebGLVertexArrayObject;
  }
  let made: Made | null = null;
  const parts = (): Made => {
    if (made) return made;
    const prog = program(VS, FS);
    const sky = program(SKY_VS, SKY_FS);
    gl.useProgram(prog);
    gl.uniform1i(gl.getUniformLocation(prog, 'u_sheet'), 0);
    gl.uniform1i(gl.getUniformLocation(prog, 'u_cells'), 1);
    made = {
      prog,
      u: gl.getUniformLocation(prog, 'u'),
      sky,
      skyU: gl.getUniformLocation(sky, 'u'),
      skyVao: gl.createVertexArray(),
    };
    return made;
  };
  const places = new Map<
    string,
    { vao: WebGLVertexArrayObject; buf: WebGLBuffer; count: number; bytes: number }
  >();
  const sheets = new Map<string, { of: SheetSize; tex: WebGLTexture; cells: WebGLTexture; bytes: number }>();
  const still = (tex: WebGLTexture, min: number, mag: number) => {
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, min);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, mag);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  };
  const dropPlaces = (stamp: string) => {
    const p = places.get(stamp);
    if (!p) return;
    gl.deleteVertexArray(p.vao);
    gl.deleteBuffer(p.buf);
    places.delete(stamp);
  };
  const dropSheet = (key: string) => {
    const s = sheets.get(key);
    if (!s) return;
    gl.deleteTexture(s.tex);
    gl.deleteTexture(s.cells);
    sheets.delete(key);
  };
  return {
    setPlaces(stamp, p) {
      dropPlaces(stamp);
      if (!p) return;
      const vao = gl.createVertexArray();
      const buf = gl.createBuffer();
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, p.bytes, gl.STATIC_DRAW);
      for (const i of [0, 1, 2]) {
        gl.enableVertexAttribArray(i);
        gl.vertexAttribDivisor(i, 1);
      }
      gl.vertexAttribPointer(0, 4, gl.FLOAT, false, PLACE_BYTES, 0);
      gl.vertexAttribPointer(1, 3, gl.FLOAT, false, PLACE_BYTES, 16);
      gl.vertexAttribIPointer(2, 2, gl.UNSIGNED_SHORT, PLACE_BYTES, 28);
      gl.bindVertexArray(null);
      places.set(stamp, { vao, buf, count: p.count, bytes: p.bytes.byteLength });
    },
    setSheet(key, s) {
      dropSheet(key);
      if (!s) return;
      const tex = gl.createTexture();
      still(tex, gl.LINEAR_MIPMAP_NEAREST, gl.LINEAR);
      gl.texStorage2D(gl.TEXTURE_2D, s.levels.length, gl.RGBA8, s.width, s.height);
      s.levels.forEach((level, i) => {
        gl.texSubImage2D(
          gl.TEXTURE_2D,
          i,
          0,
          0,
          s.width >> i,
          s.height >> i,
          gl.RGBA,
          gl.UNSIGNED_BYTE,
          level,
        );
      });
      const cells = gl.createTexture();
      const { data, height } = packCells(s.cells);
      still(cells, gl.NEAREST, gl.NEAREST);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, CELLS_WIDTH, height, 0, gl.RGBA, gl.FLOAT, data);
      gl.bindTexture(gl.TEXTURE_2D, null);
      sheets.set(key, { of: sheetSize(s), tex, cells, bytes: sheetBytes(s) });
    },
    sheet: (key) => sheets.get(key)?.of,
    has: (stamp, key) => places.has(stamp) && sheets.has(key),
    draw(stamp, key, u) {
      const [p, s] = [places.get(stamp), sheets.get(key)];
      if (!p || !s || p.count === 0) return;
      const m = parts();
      gl.useProgram(m.prog);
      gl.uniform4fv(m.u, u);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, s.cells);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, s.tex);
      gl.bindVertexArray(p.vao);
      // A mirrored place turns its quad over: nothing is culled.
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, p.count);
      gl.bindVertexArray(null);
      gl.bindTexture(gl.TEXTURE_2D, null);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, null);
      gl.activeTexture(gl.TEXTURE0);
    },
    sky(u) {
      const m = parts();
      gl.useProgram(m.sky);
      gl.uniform4fv(m.skyU, u);
      gl.bindVertexArray(m.skyVao);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.bindVertexArray(null);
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
      if (!made) return;
      gl.deleteProgram(made.prog);
      gl.deleteProgram(made.sky);
      gl.deleteVertexArray(made.skyVao);
      made = null;
    },
  };
}
