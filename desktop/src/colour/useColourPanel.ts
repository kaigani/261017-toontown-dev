// The Colour panel's reads (M7 design note 3 §3.2, §3.6): the palette list, the shown palette (its swatches in the
// current scene's style, `colour.swatch.list`, and its styles, `colour.style.list`), the current colour and the current
// scene's styles, each read when the panel mounts and again when an engine event says it changed, nothing
// else (memory: one-command engine queues re-reads). Each read kind has its own gate (answers out of order apply only
// when newest) and its own queue (at most one more read in flight). The panel subscribes before it reads (D-86 item 2).
import { useCallback, useEffect, useRef, useState } from 'react';

import { useShell } from '../state/context';
import { readGate, readQueue } from '../state/readGate';
import {
  parseCurrent,
  parsePalette,
  parsePaletteList,
  parseSceneStyles,
  parseStyleList,
  parseSwatchList,
  readsFor,
  type ColourRead,
  type CurrentColour,
  type PaletteList,
  type ShownPalette,
} from './colourModel';

export interface ColourPanelState {
  readonly palettes: PaletteList | null;
  /** The shown palette (design note 3 §3.6): `colour.swatch.list` and `colour.style.list`, with the thumbnails of
   *  `colour.palette.get` when it holds a texture. */
  readonly palette: ShownPalette | null;
  readonly current: CurrentColour | null;
  readonly sceneStyles: Readonly<Record<string, string>> | null;
}

/** The thumbnail side the chips ask for (design note 3 §3.3): the chip's size at twice the pixel density. */
export const THUMBNAIL_SIZE = 40;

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

  // Named `run` so each read is a literal call site the parity gate reads (D-35).
  const run = useCallback(
    async (command: string, params: Record<string, unknown>): Promise<unknown> => {
      const env = await engine.run(command, params).done;
      return env.status === 'ok' ? env.result : undefined;
    },
    [engine],
  );

  const read = useCallback(
    (kind: ColourRead): void => {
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
            // The current palette's id comes from its own read when none is known yet.
            let id = shown.current;
            if (id === null) {
              const list = parsePaletteList(await run('colour.palette.list', {}));
              id = list?.currentPaletteId ?? null;
            }
            if (id === null) {
              if (live()) setPalette(null);
              return;
            }
            // The swatches in the style the kernel resolves for the current scene, and the styles with their scenes.
            const list = parseSwatchList(await run('colour.swatch.list', { paletteId: id }));
            const styles = parseStyleList(await run('colour.style.list', { paletteId: id }));
            if (!list || !styles) {
              if (live()) setPalette(null);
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
              setPalette({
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
    [gates, queues, run],
  );

  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });

  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    const all = () => {
      for (const k of ['palettes', 'current', 'sceneStyles', 'palette'] as const) reader.current(k);
    };
    all();
    void engine
      .onEvent((e) => {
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
  }, [engine]);

  // The shown palette changed (another palette selected): read it.
  useEffect(() => {
    if (shownId !== null && shownId !== palette?.id) reader.current('palette');
  }, [shownId, palette?.id]);

  return { palettes, palette, current, sceneStyles };
}
