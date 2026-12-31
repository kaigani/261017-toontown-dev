// The Colour panel's reads (M7 design note 3 §3.2, §3.6): the palette list, the shown palette (its swatches in the
// current scene's style, `colour.swatch.list`, and its styles, `colour.style.list`), the current colour and the current
// scene's styles, each read when the panel mounts and again when an engine event says it changed, nothing
// else (memory: one-command engine queues re-reads). Each read kind has its own gate (answers out of order apply only
// when newest) and its own queue (at most one more read in flight). The panel subscribes before it reads (D-86 item 2).
// One swatch's edit or move reads that swatch alone, `colour.swatch.get` (ruling G-21 item 4), while it is the only
// swatch event of its revision: a batch that moves two swatches emits both at one revision, the first one's read may
// already be out when the second arrives, and each answer's place then counts both moves (ruling G-25 item 1).
import { useCallback, useEffect, useRef, useState } from 'react';

import { previewSourceOf, type PreviewValue } from '../canvas/colourPreview';
import type { EngineApi } from '../ipc';
import { useShell } from '../state/context';
import { readGate, readQueue } from '../state/readGate';
import {
  MAX_SWATCH_READS,
  parseCurrent,
  parsePalette,
  parsePaletteList,
  parseSceneStyles,
  parseStyleList,
  parseSwatchGet,
  parseSwatchList,
  readsFor,
  staleSwatch,
  withSwatches,
  type ColourRead,
  type CurrentColour,
  type PaletteList,
  type ReadSwatch,
  type ShownPalette,
  type StaleSwatch,
} from './colourModel';

export interface ColourPanelState {
  readonly palettes: PaletteList | null;
  /** The shown palette (design note 3 §3.6): `colour.swatch.list` and `colour.style.list`, with the thumbnails of
   *  `colour.palette.get` when it holds a texture. */
  readonly palette: ShownPalette | null;
  readonly current: CurrentColour | null;
  readonly sceneStyles: Readonly<Record<string, string>> | null;
  /** The editor's pending values the chips show in place of the palette's (03 §6.3), by colour id. */
  readonly previews: ReadonlyMap<string, PreviewValue>;
}

/** The thumbnail side the chips ask for (design note 3 §3.3): the chip's size at twice the pixel density. */
export const THUMBNAIL_SIZE = 40;

function changedRev(payload: unknown): number | null {
  const rev = (payload as { documentRev?: unknown } | null)?.documentRev;
  return typeof rev === 'number' ? rev : typeof rev === 'bigint' ? Number(rev) : null;
}

const NO_PREVIEWS: ReadonlyMap<string, PreviewValue> = new Map();

/**
 * The pending values of the colour editor for the style the palette is shown in (03 §6.3 "the swatch and all artwork
 * using it update while the user drags"; ruling G-25 item 10), from the window's one relay source, which the canvases
 * draw from. Nothing of the kernel's. A cleared value goes at once when the palette shown is up to date (a cancel);
 * after a commit it stays until the palette is read again, so the chip does not go back to the old colour between the
 * two.
 */
function usePanelPreviews(
  engine: EngineApi,
  palette: ShownPalette | null,
  asked: { readonly current: number },
  shownAt: { readonly current: number },
): ReadonlyMap<string, PreviewValue> {
  const [held, setHeld] = useState<{ styleId: string | null; values: ReadonlyMap<string, PreviewValue> }>({
    styleId: null,
    values: NO_PREVIEWS,
  });
  const styleId = palette?.styleId ?? null;
  useEffect(() => {
    const src = previewSourceOf(engine);
    const changed = () => {
      const now = styleId === null ? NO_PREVIEWS : src.inStyle(styleId);
      setHeld((was) => {
        if (was.styleId === styleId && was.values.size === 0 && now.size === 0) return was;
        const behind = was.styleId === styleId && shownAt.current !== asked.current;
        return { styleId, values: behind ? new Map([...was.values, ...now]) : now };
      });
    };
    // At each palette read too: an up-to-date palette holds the committed value itself.
    changed();
    return src.subscribe(changed);
  }, [engine, palette, styleId, asked, shownAt]);
  return held.styleId === styleId ? held.values : NO_PREVIEWS;
}

export function useColourPanel(): ColourPanelState {
  const { engine } = useShell();
  const [palettes, setPalettes] = useState<PaletteList | null>(null);
  const [palette, setPalette] = useState<ShownPalette | null>(null);
  const [current, setCurrent] = useState<CurrentColour | null>(null);
  const [sceneStyles, setSceneStyles] = useState<Readonly<Record<string, string>> | null>(null);
  const [gates] = useState(() => ({
    palettes: readGate(),
    palette: readGate(),
    current: readGate(),
    sceneStyles: readGate(),
  }));
  const [queues] = useState(() => ({
    palettes: readQueue(),
    palette: readQueue(),
    current: readQueue(),
    sceneStyles: readQueue(),
  }));
  // The palette shown: the list's current palette, else the current colour's.
  const shownId = palettes?.currentPaletteId ?? current?.paletteId ?? null;
  const shown = useRef<string | null>(shownId);
  useEffect(() => {
    shown.current = shownId;
  });
  // The palette list as last read: the shown palette's name and whether it is hidden.
  const listed = useRef<PaletteList | null>(palettes);
  useEffect(() => {
    listed.current = palettes;
  });

  // What the next palette read owes: the whole palette, or only the swatches events named (the queue keeps one read
  // waiting, so what each event asked is kept here, not in the read).
  const owed = useRef<{ whole: boolean; swatches: Map<string, StaleSwatch> }>({
    whole: false,
    swatches: new Map(),
  });
  // The shown palette as last set, the base of a one-swatch read.
  const held = useRef<ShownPalette | null>(null);
  // How many palette reads were asked for, and how many of them the read in flight and those before it answer: while
  // they differ, or the read in flight has not shown its answer, what the panel shows is older than an event it heard.
  const asked = useRef(0);
  const answering = useRef(0);
  const shownAt = useRef(0);
  const show = useCallback((p: ShownPalette | null) => {
    held.current = p;
    shownAt.current = answering.current;
    setPalette(p);
  }, []);
  const previews = usePanelPreviews(engine, palette, asked, shownAt);

  // Named `run` so each read is a literal call site the parity gate reads (D-35).
  const run = useCallback(
    async (command: string, params: Record<string, unknown>): Promise<unknown> => {
      try {
        const env = await engine.run(command, params).done;
        return env.status === 'ok' ? env.result : undefined;
      } catch {
        // A call that never reached the kernel is as a refused one: the read has no answer (ruling G-25 item 13).
        return undefined;
      }
    },
    [engine],
  );

  /** The shown palette with the named swatches read again, or null when it must be read whole. */
  const readSwatches = useCallback(
    async (stale: ReadonlyMap<string, StaleSwatch>): Promise<ShownPalette | null> => {
      const base = held.current;
      if (base?.id !== shown.current || stale.size > MAX_SWATCH_READS) return null;
      const reads: { stale: StaleSwatch; read: ReadSwatch }[] = [];
      for (const [colourId, s] of stale) {
        const texture = base.swatches.find((x) => x.colourId === colourId)?.kind === 'texture';
        const env = await engine
          .run('colour.swatch.get', {
            colourId,
            ...(texture ? { thumbnail: true, thumbnailSize: THUMBNAIL_SIZE } : {}),
          })
          .done.catch(() => null);
        const got = env?.status === 'ok' ? parseSwatchGet(env.result, env.documentRev) : null;
        if (!got) return null;
        reads.push({ stale: s, read: got });
      }
      return withSwatches(base, reads);
    },
    [engine],
  );

  const read = useCallback(
    (kind: ColourRead, swatch?: { readonly colourId: string; readonly stale: StaleSwatch }): void => {
      if (kind === 'palette') {
        asked.current += 1;
        const o = owed.current;
        if (swatch) {
          const was = o.swatches.get(swatch.colourId);
          o.swatches.set(swatch.colourId, {
            moved: swatch.stale.moved || was?.moved === true,
            rev: swatch.stale.moved ? swatch.stale.rev : (was?.rev ?? swatch.stale.rev),
          });
        } else o.whole = true;
      }
      queues[kind](async () => {
        const live = gates[kind]();
        switch (kind) {
          case 'palettes': {
            const v = parsePaletteList(await run('colour.palette.list', {}));
            if (live()) setPalettes(v);
            return;
          }
          case 'current': {
            const v = parseCurrent(await run('colour.current.get', {}));
            if (live()) setCurrent(v);
            return;
          }
          case 'sceneStyles': {
            const v = parseSceneStyles(await run('colour.sceneStyles.get', {}));
            if (live()) setSceneStyles(v);
            return;
          }
          case 'palette': {
            answering.current = asked.current;
            const { whole, swatches: stale } = owed.current;
            owed.current = { whole: false, swatches: new Map() };
            if (!whole) {
              const next = await readSwatches(stale);
              if (!live()) return;
              if (next) {
                show(next);
                return;
              }
            }
            // The current palette's id comes from its own read when none is known yet.
            let id = shown.current;
            if (id === null) {
              const list = parsePaletteList(await run('colour.palette.list', {}));
              id = list?.currentPaletteId ?? null;
            }
            if (id === null) {
              if (live()) show(null);
              return;
            }
            // The swatches in the style the kernel resolves for the current scene, and the styles with their scenes.
            // Asked together: a busy engine answers the second as soon as the first (G-21 item 4, the mount's time).
            const [swatchAnswer, styleAnswer] = await Promise.all([
              run('colour.swatch.list', { paletteId: id }),
              run('colour.style.list', { paletteId: id }),
            ]);
            const list = parseSwatchList(swatchAnswer);
            const styles = parseStyleList(styleAnswer);
            if (!list || !styles) {
              if (live()) show(null);
              return;
            }
            let swatches = list.swatches;
            // A texture's chip is the kernel's thumbnail: asked for only while the palette holds a texture, as the
            // kernel renders one for every swatch it is asked for.
            if (swatches.some((s) => s.kind === 'texture')) {
              const thumbs = parsePalette(
                await run('colour.palette.get', {
                  paletteId: id,
                  thumbnails: true,
                  thumbnailSize: THUMBNAIL_SIZE,
                }),
              );
              const by = new Map((thumbs?.swatches ?? []).map((s) => [s.colourId, s.thumbnail]));
              swatches = swatches.map((s) => {
                const t = by.get(s.colourId);
                return t === undefined ? s : { ...s, thumbnail: t };
              });
            }
            const ref = listed.current?.palettes.find((x) => x.id === list.paletteId);
            if (live())
              show({
                id: list.paletteId,
                name: ref?.name ?? '',
                hidden: ref?.hidden ?? false,
                styleId: list.styleId,
                styles,
                swatches,
              });
            return;
          }
        }
      });
    },
    [gates, queues, readSwatches, run, show],
  );

  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });

  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    // The document's revision as the last `doc.changed` told it: it comes before the colour events of its step.
    let rev: number | null = null;
    // The revision of the last swatch event of the shown palette: a second one at it reads the palette whole.
    let swatchRev: number | null | undefined;
    const all = () => {
      for (const k of ['palettes', 'current', 'sceneStyles', 'palette'] as const) reader.current(k);
    };
    all();
    void engine
      .onEvent((e) => {
        if (e.name === 'project.opened' || e.name === 'project.closed') {
          // Nothing of the old project is shown while the new one's is read (ruling G-51 item 2).
          shown.current = null;
          rev = null;
          swatchRev = undefined;
          setPalettes(null);
          setCurrent(null);
          setSceneStyles(null);
          show(null);
        }
        if (e.name === 'doc.changed') rev = changedRev(e.payload);
        const one = staleSwatch(e.name, e.payload, shown.current, rev);
        if (one) {
          // A lone edit is safe without a known revision: it is put in by id (a move then reads the palette whole).
          const alone = rev === null || swatchRev !== rev;
          swatchRev = rev;
          if (alone) reader.current('palette', one);
          else reader.current('palette');
          return;
        }
        for (const k of readsFor(e.name, e.payload, shown.current)) reader.current(k);
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed: a change between the first reads and the subscription is not lost.
        all();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, show]);

  // The shown palette changed (another palette selected): read it.
  useEffect(() => {
    if (shownId !== null && shownId !== palette?.id) reader.current('palette');
  }, [shownId, palette?.id]);

  return { palettes, palette, current, sceneStyles, previews };
}
