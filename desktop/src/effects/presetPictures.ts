// The presets' pictures (06 §3.7; M7 C7.2b, design note 5 §5.3): the kernel's own renders of a fixed sample, the same in
// every project. The pictures and what makes them stale are kept in one place, for as long as the window lives (ruling
// G-51 item 1): a preset replaced while no grid is shown is heard too, so its old picture is not shown again.
import type { EngineApi } from '../ipc';

export interface PresetPictures {
  /** The picture held of a preset, as a data URL. */
  get(presetId: string): string | undefined;
  /** Tells `fn` the preset's picture, now and whenever it changes (`undefined` until it is here), and asks the kernel for
   *  one that is not held; answers the watch's end. */
  watch(presetId: string, fn: (url: string | undefined) => void): () => void;
}

/** So many pictures are held; the oldest goes first. A button in view keeps the one it was told. */
const MAX_PICTURES = 200;

export function createPresetPictures(engine: EngineApi): PresetPictures {
  const held = new Map<string, string>();
  // How often the kernel has said that a preset changed, and the count at which its picture was last asked for.
  const changes = new Map<string, number>();
  const asked = new Map<string, number>();
  const watchers = new Map<string, Set<(url: string | undefined) => void>>();
  const tell = (id: string, url: string | undefined) => {
    for (const fn of watchers.get(id) ?? []) fn(url);
  };
  // Asked once subscribed: no change falls between a picture's read and the first notice heard (D-86 item 2).
  const subscribed = engine
    .onEvent((e) => {
      if (e.name !== 'fx.preset.changed') return;
      const id = (e.payload as { presetId?: unknown } | undefined)?.presetId;
      if (typeof id !== 'string') return;
      changes.set(id, (changes.get(id) ?? 0) + 1);
      held.delete(id);
      tell(id, undefined);
      if (watchers.has(id)) ask(id);
    })
    .then(
      () => undefined,
      () => undefined,
    );
  function ask(id: string) {
    const at = changes.get(id) ?? 0;
    if (asked.get(id) === at) return;
    asked.set(id, at);
    void subscribed
      .then(() => engine.run('fx.preset.get', { presetId: id, includeThumbnail: true }).done)
      .catch(() => null)
      .then((env) => {
        // The answer of an older version is not written.
        if ((changes.get(id) ?? 0) !== at) return;
        asked.delete(id);
        const png = (env?.result as { thumbnail?: unknown } | undefined)?.thumbnail;
        if (env?.status !== 'ok' || typeof png !== 'string') return;
        const oldest = held.keys().next().value;
        if (held.size >= MAX_PICTURES && oldest !== undefined) held.delete(oldest);
        const url = `data:image/png;base64,${png}`;
        held.set(id, url);
        tell(id, url);
      });
  }
  return {
    get: (id) => held.get(id),
    watch(id, fn) {
      const all = watchers.get(id) ?? new Set();
      all.add(fn);
      watchers.set(id, all);
      const url = held.get(id);
      fn(url);
      if (url === undefined) ask(id);
      return () => {
        all.delete(fn);
        if (all.size === 0 && watchers.get(id) === all) watchers.delete(id);
      };
    },
  };
}

const windows = new WeakMap<EngineApi, PresetPictures>();

/** The window's pictures over its engine: one subscription, for the window's life. */
export function presetPicturesOf(engine: EngineApi): PresetPictures {
  const known = windows.get(engine);
  if (known) return known;
  const made = createPresetPictures(engine);
  windows.set(engine, made);
  return made;
}
