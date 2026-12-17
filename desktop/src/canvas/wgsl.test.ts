// No shader declares a name that WGSL reserves: a module with one does not compile, and what it draws is missing without
// a word (found by scripts/c73b-particle-views.py: `move` and `of`).

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

/** The language's reserved words and keywords (its specification, "Keyword and Token Summary"). */
const RESERVED = new Set(
  (
    'NULL Self abstract active alignas alignof as asm asm_fragment async attribute auto await become cast catch class ' +
    'co_await co_return co_yield coherent column_major common compile compile_fragment concept const_cast consteval ' +
    'constexpr constinit crate debugger decltype delete demote demote_to_helper do dynamic_cast enum explicit export ' +
    'extends extern external fallthrough filter final finally friend from fxgroup get goto groupshared highp impl ' +
    'implements import inline instanceof interface layout lowp macro macro_rules match mediump meta mod module move mut ' +
    'mutable namespace new nil noexcept noinline nointerpolation non_coherent noncoherent noperspective null nullptr of ' +
    'operator package packoffset partition pass patch pixelfragment precise precision premerge priv protected pub public ' +
    'readonly ref regardless register reinterpret_cast require resource restrict self set shared sizeof smooth snorm ' +
    'static static_assert static_cast std subroutine super target template this thread_local throw trait try type typedef ' +
    'typeid typename typeof union unless unorm unsafe unsized use using varying virtual volatile wgsl where with ' +
    'writeonly yield alias break case const const_assert continue continuing default diagnostic discard else enable false ' +
    'fn for if let loop override requires return struct switch true var while'
  ).split(' '),
);

/** The names a shader declares: after `let`, `var`, `fn` and the like, and before a type. */
function declared(code: string): string[] {
  const text = code.replace(/\/\/.*$/gm, '').replace(/\$\{[^}]*\}/g, '0');
  const after = text.matchAll(/\b(?:let|var(?:<[^>]*>)?|const|override|fn|struct|alias)\s+([A-Za-z_]\w*)/g);
  const typed = text.matchAll(/([A-Za-z_]\w*)\s*:\s*[A-Za-z]/g);
  return [...after, ...typed].map((m) => m[1] ?? '');
}

const here = join(process.cwd(), 'src', 'canvas');
const shaders = readdirSync(here)
  .filter((name) => /^webgpu.*\.ts$/.test(name) && !name.endsWith('.test.ts'))
  .flatMap((name) =>
    [...readFileSync(join(here, name), 'utf8').matchAll(/\/\* wgsl \*\/ `([^`]*)`/g)].map(
      (m) => [name, m[1] ?? ''] as const,
    ),
  );

describe('the WGSL shaders', () => {
  it('are found', () => {
    expect(shaders.length).toBeGreaterThanOrEqual(7);
    expect(declared('let move = 1; @location(2) of: vec2u')).toEqual(['move', 'of']);
  });

  it.each(shaders)('of %s declare no reserved word', (_, code) => {
    expect(declared(code).length).toBeGreaterThan(0);
    expect(declared(code).filter((name) => RESERVED.has(name) || name.startsWith('__'))).toEqual([]);
  });
});
