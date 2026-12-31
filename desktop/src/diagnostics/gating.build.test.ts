// @vitest-environment node
/// <reference types="node" />
// C0.4: the M0 diagnostics are compiled only into the diagnostics build. The real app is bundled with the project's
// Vite config in both modes; the default (production) bundle must contain no spike page, no spike chunk and no
// diagnostic command name in any emitted file (source maps included), while the diagnostics bundle contains all of
// them (the control that shows the scan can see them). The command names come from the host's single registry in
// src-tauri/src/lib.rs, so a command added there is checked here too.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

import { build } from 'vite';
import { describe, expect, it } from 'vitest';

const desktop = fileURLToPath(new URL('../../', import.meta.url));
const T = 180_000;

/** Command names (last path segment) of one `command_registry![...]` block of lib.rs. */
function registry(
  source: string,
  cfg: 'not(feature = "m0-diagnostics")' | 'feature = "m0-diagnostics"',
): string[] {
  const marker = `#[cfg(${cfg})]\ncommand_registry![`;
  const start = source.indexOf(marker);
  if (start < 0) throw new Error(`no registry for cfg(${cfg}) in lib.rs`);
  const body = source.slice(start + marker.length, source.indexOf(']', start + marker.length));
  return body
    .split(',')
    .map((path) => path.trim().split('::').pop() ?? '')
    .filter((name) => name !== '');
}

const lib = readFileSync(`${desktop}src-tauri/src/lib.rs`, 'utf8').replace(/\r\n/g, '\n');
const PRODUCT = registry(lib, 'not(feature = "m0-diagnostics")');
const DIAGNOSTIC = registry(lib, 'feature = "m0-diagnostics"').filter((name) => !PRODUCT.includes(name));

/** Every file the build emits, by name, as text. */
async function emitted(mode: 'production' | 'diagnostics'): Promise<Map<string, string>> {
  const result = await build({
    configFile: `${desktop}vite.config.ts`,
    root: desktop,
    mode,
    logLevel: 'silent',
    build: { write: false },
  });
  const files = new Map<string, string>();
  for (const r of Array.isArray(result) ? result : [result]) {
    if (!('output' in r)) continue;
    for (const o of r.output) {
      const text = o.type === 'chunk' ? o.code : typeof o.source === 'string' ? o.source : '';
      files.set(o.fileName, text);
      if (o.type === 'chunk' && o.map) files.set(`${o.fileName}.map`, JSON.stringify(o.map));
    }
  }
  return files;
}

describe('M0 diagnostics gating (C0.4)', () => {
  it('reads both registries from lib.rs', () => {
    // M4 C4.1 adds the shell's product commands (ADR-0021); the diagnostic ones are unchanged.
    expect(PRODUCT).toEqual([
      'ping',
      'app_info',
      'run_command',
      'cancel_request',
      'request_progress',
      'report_shell',
      'dispatch_key',
      'availability',
      'pick_path',
      'startup',
      'restart_engine',
      'canvas_scene',
      'canvas_load',
      'canvas_image',
      'canvas_skin',
      'canvas_picture',
      'preview_picture',
      'canvas_particles',
      'canvas_sprites',
      'gesture_commit',
      'gesture_abort',
      // M5 ruling E-52: the window's answer to an agent's Shift+F10 (what it did with the routed request).
      'context_menu_answer',
      // M5 ruling E-56: the window's thumbnails, read off the document thread.
      'thumbnails_read',
      // M5 C5.2b: the Exposure Sheet's view state when the panel mounts.
      'xsheet_view_read',
      'canvas_presence',
      // D-62 item 2: Preferences › Agent access shows the agent token to the person (never a registry command).
      'agent_token',
      'token_hidden',
      'page_ready',
      'token_field',
      'token_rect',
      // M4 C4.4b (design note 5 §4): the Text tool's editor feeds the kernel's input path.
      'text_input',
      // M5 C5.1b (view note §3): the Timeline's presses and releases through the timing-gesture interpreter.
      'timing_gesture',
      // M6 C6.1b (design note 2 §7): a scene view's press and abort, the release through gesture_commit.
      'scene_gesture',
      // D-86 item 2: the agents' running requests, for a window that mounts while one acts.
      'agent_acting',
      // M6 C6.2b (design note 10 §2): the animation window's kernel reads.
      'function_plot',
      'scene_path_preview',
      // M6 C6.3 fix pass (ruling F-131 item 1): a bone drag's live preview.
      'scene_bone_preview',
      // M7 C7.2b (design note 5 §2): the value an effect's slider or handle holds before its release.
      'fx_preview',
      'record_dots',
      'motion_points',
      // M7 C7.3b (design note 7 §6.1): the page of a particle effect.
      'effect_page',
      'colour_preview',
      'properties_page',
      'colour_editor_target',
      'colour_editor_done',
      'colour_editor_refused',
      // M7 C7.1b (design note 3 §6): the Edit Texture tool's press and drag preview.
      'fill_press',
      'fill_preview',
    ]);
    expect(DIAGNOSTIC).toContain('bench_plan');
    expect(DIAGNOSTIC).toContain('spike_canvas_scene');
    // 12 until M5 C5.1b, which added the Timeline three-way check's four (timing_check.rs);
    // 16 until M7 C7.1b, which added the layout check's four (layout_check.rs, ruling G-28 item 4);
    // 20 until M8 C8.1b, which added the sync receipt's click track and heard position (timing_sync, SI-281).
    expect(DIAGNOSTIC.filter((name) => name.startsWith('layout_check'))).toHaveLength(4);
    expect(DIAGNOSTIC).toContain('timing_sync');
    expect(DIAGNOSTIC.length).toBe(21);
  });

  it(
    'the default build contains no spike page and names no diagnostic command',
    async () => {
      const files = await emitted('production');
      expect([...files.keys()].filter((f) => f.includes('Spike'))).toEqual([]);
      for (const [file, text] of files) {
        for (const name of DIAGNOSTIC) expect(text.includes(name), `${name} in ${file}`).toBe(false);
        // A source map carries App.tsx's source text, whose dead branch names the pages; emitted code must not.
        if (!file.endsWith('.map'))
          expect(/TabletSpike|CanvasSpike/.test(text), `spike page in ${file}`).toBe(false);
      }
      // The product commands are still there.
      const all = [...files.values()].join('\n');
      for (const name of PRODUCT)
        expect(all.includes(`'${name}'`) || all.includes(`"${name}"`), name).toBe(true);
    },
    T,
  );

  it(
    'the diagnostics build contains both spike pages and every diagnostic command (control)',
    async () => {
      const files = await emitted('diagnostics');
      const names = [...files.keys()];
      expect(names.some((f) => f.includes('TabletSpike'))).toBe(true);
      expect(names.some((f) => f.includes('CanvasSpike'))).toBe(true);
      const code = [...files]
        .filter(([f]) => !f.endsWith('.map'))
        .map(([, t]) => t)
        .join('\n');
      for (const name of DIAGNOSTIC) expect(code.includes(name), name).toBe(true);
    },
    T,
  );
});
