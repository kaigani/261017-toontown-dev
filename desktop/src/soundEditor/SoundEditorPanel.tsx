// The sound element editor panel (07 §9; 01 §5.2 `soundEditor`; M8 design note 6). The kernel holds the working copy
// (`sound.editor.open` / `close`, design note 2 §4): every control sends a sound command on the element, which edits the
// copy while the editor is open, and the panel reads the copy again after `sound.element.changed`. OK commits the copy
// as one Edit Sound step, Cancel drops it. The transports (07 §9.2, §9.3) play through `sound.play` and stop through
// `sound.stop`; while one plays the panel reads the editor's state every POLL_MS, and the kernel moves the current-frame
// indicator and the playback pointer to what is heard (`playing`). With Scrubbing on, a drag of the indicator or of
// the pointer sends each new position at once, and the kernel plays the audio around it (07 §8.3).
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { ContextMenu } from '../shell/ContextMenu';
import { menuAt, type MenuAt, type MenuGroup } from '../shell/contextMenuModel';
import { NumericField } from '../shell/NumericField';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { clips as clipsFullScale, useAssetWave, useWaveforms } from '../sound/waveforms';
import { drawElement, drawSource } from './draw';
import {
  clampScroll,
  follow,
  frameContent,
  frameSpan,
  sourceContent,
  TAIL,
  timeSpan,
  wheelPx,
} from './scroll';
import {
  ELEMENT,
  elementDrag,
  elementTarget,
  framePx,
  secondPx,
  sendPlanned,
  SOURCE_HEIGHT,
  sourceDrag,
  sourceTarget,
  type Command,
  type ElementGhost,
  type ElementTarget,
  type SourceGhost,
  type SourceTarget,
} from './gesture';
import {
  parseEditorState,
  parsePlacements,
  propertiesLine,
  parseStreamed,
  shownKey,
  startRange,
  stopRange,
  type EditorPlacement,
  type EditorState,
} from './model';

/** The events after which the panel reads the editor again. */
const REREAD = new Set([
  'shell.soundEditor',
  'sound.element.changed',
  'doc.changed',
  'doc.undone',
  'doc.redone',
  'project.opened',
  'project.closed',
]);
const ELEMENT_HEIGHT = ELEMENT.barTop + ELEMENT.barHeight + ELEMENT.strip + 8;
/** How often the panel reads the editor while one of its transports plays (milliseconds). */
const POLL_MS = 40;
/** The current-sound panel's least height (pixels): the ruler and an area to drag the envelope in. */
const LEAST_SOURCE_HEIGHT = 64;

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

/** A canvas's width in CSS pixels, followed as its box changes (400 until it is measured). */
function useWidth(ref: RefObject<HTMLCanvasElement | null>, open: boolean): number {
  const [width, setWidth] = useState(400);
  useEffect(() => {
    const c = ref.current;
    if (!c || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      setWidth(Math.max(1, Math.round(c.clientWidth)));
    });
    ro.observe(c);
    return () => {
      ro.disconnect();
    };
  }, [ref, open]);
  return width;
}

/** The current-sound panel's height: SOURCE_HEIGHT, or less when the box that scrolls the panel is lower, so the whole
 *  canvas can be brought into view in a low dock (H-26 item 2: 115 pixels at 150 percent in a 1024 x 640 window). */
function useFitHeight(ref: RefObject<HTMLElement | null>, open: boolean): number {
  const [height, setHeight] = useState(SOURCE_HEIGHT);
  useEffect(() => {
    let box: HTMLElement | null = ref.current?.parentElement ?? null;
    while (box && !/(auto|scroll|hidden|clip)/.test(getComputedStyle(box).overflowY)) box = box.parentElement;
    if (!box || typeof ResizeObserver === 'undefined') return;
    const scroller = box;
    const fit = () => {
      setHeight(
        Math.round(Math.min(SOURCE_HEIGHT, Math.max(LEAST_SOURCE_HEIGHT, scroller.clientHeight - 8))),
      );
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(scroller);
    return () => {
      ro.disconnect();
    };
  }, [ref, open]);
  return height;
}

/** A canvas sized to its box (device pixels), redrawn by `draw` whenever its inputs change. */
function useCanvas(
  ref: RefObject<HTMLCanvasElement | null>,
  draw: (ctx: CanvasRenderingContext2D, width: number) => void,
  width: number,
  height: number,
): void {
  useEffect(() => {
    const c = ref.current;
    const ctx = c?.getContext('2d');
    if (!c || !ctx) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(width * dpr);
    c.height = Math.round(height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    draw(ctx, width);
  });
}

interface Drag<T> {
  readonly target: T;
  readonly from: { x: number; y: number };
  readonly pointerId: number;
}

export function SoundEditorPanel() {
  useRenderProbe('SoundEditorPanel');
  const { engine } = useShell();
  const actions = useActions();
  const [state, setState] = useState<EditorState | null>(null);
  const [placements, setPlacements] = useState<readonly EditorPlacement[]>([]);
  const [name, setName] = useState('');
  const [streamed, setStreamed] = useState(false);
  const [currentElement, setCurrentElement] = useState<string | null>(null);
  const [elementGhost, setElementGhost] = useState<ElementGhost | null>(null);
  const [sourceGhost, setSourceGhost] = useState<SourceGhost | null>(null);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const [closing, setClosing] = useState(false);
  const gate = useReadGate();
  const elementDragRef = useRef<Drag<ElementTarget> | null>(null);
  const sourceDragRef = useRef<Drag<SourceTarget> | null>(null);
  /** The last position sent during a scrubbing drag (each new one is sent once). */
  const lastLive = useRef('');

  const read = useCallback((): void => {
    const live = gate();
    void (async () => {
      const env = await engine.run('sound.editor.state.get', {}).done;
      if (!live()) return;
      const s = env.status === 'ok' ? parseEditorState(env.result) : null;
      const sel = await engine.run('cell.selection.get', {}).done;
      if (!live()) return;
      const cur = obj(sel.status === 'ok' ? sel.result : null)['currentElementId'];
      setCurrentElement(typeof cur === 'string' ? cur : null);
      if (!s?.open || s.elementId === null) {
        setState(s);
        setPlacements([]);
        setName('');
        return;
      }
      const [list, el] = await Promise.all([
        engine.run('sound.placement.list', { elementId: s.elementId }).done,
        engine.run('element.get', { elementId: s.elementId }).done,
      ]);
      if (!live()) return;
      setState(s);
      setPlacements(list.status === 'ok' ? (parsePlacements(list.result) ?? []) : []);
      setStreamed(list.status === 'ok' && parseStreamed(list.result));
      const n = obj(el.status === 'ok' ? el.result : null)['name'];
      setName(typeof n === 'string' ? n : '');
    })().catch(() => undefined);
  }, [engine, gate]);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    read();
    void engine
      .onEvent((e) => {
        if (REREAD.has(e.name) || e.name === 'cell.selection.changed') reader.current();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        reader.current();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, read]);

  // While a transport plays, the indicator and the pointer follow the sound (the kernel's `playing`, 07 §9.2).
  const playingId = state?.playing?.playbackId ?? null;
  useEffect(() => {
    if (playingId === null) return;
    let stopped = false;
    let timer = 0;
    const tick = () => {
      void engine
        .run('sound.editor.state.get', {})
        .done.then((env) => {
          if (stopped) return;
          const s = env.status === 'ok' ? parseEditorState(env.result) : null;
          if (s?.open) setState(s);
          if (s?.playing?.playbackId === playingId) timer = window.setTimeout(tick, POLL_MS);
        })
        .catch(() => undefined);
    };
    timer = window.setTimeout(tick, POLL_MS);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [engine, playingId]);

  const open = state?.open === true;
  const elementId = state?.elementId ?? null;
  const index = placements.findIndex((p) => p.id === state?.selectedPlacementId);
  const selected = index >= 0 ? (placements[index] ?? null) : null;
  const zoom = state?.zoom ?? 50;
  const shown = shownKey(state, placements);

  const send = useCallback(
    async (commands: readonly Command[]) => {
      for (const c of commands) {
        const env = await sendPlanned((id, p) => actions.run(id, p), c);
        if (env.status !== 'ok') break;
      }
    },
    [actions],
  );

  // ----- availability of the commanded buttons (O-10) ----------------------------------------------------------------
  const refs = useMemo<CommandRef[]>(() => {
    const r: CommandRef[] = [];
    if (!open || elementId === null) {
      if (currentElement !== null)
        r.push({ commandId: 'sound.editor.open', params: { elementId: currentElement } });
      return r;
    }
    r.push({ commandId: 'sound.play', params: { elementId } });
    r.push({ commandId: 'sound.stop', params: {} });
    r.push({ commandId: 'sound.import', params: { elementId } });
    if (selected) {
      r.push({ commandId: 'sound.placement.remove', params: { placementId: selected.id } });
      r.push({ commandId: 'sound.play', params: { placementId: selected.id } });
    }
    return r;
  }, [open, elementId, currentElement, selected]);
  const availability = useAvailability(refs);

  // ----- the element panel --------------------------------------------------------------------------------------------
  // The waveforms (M8 C8.1b): each placement's mix as the working copy has it, read again when the placement changes
  // (a held edit raises no sound.element.changed, so what it changes is in the key); the selected placement's source in
  // seconds, with its duration.
  const clips = useMemo(
    () =>
      placements.map((p) => ({
        clipId: p.id,
        from: p.startFrame,
        to: p.stopFrame,
        file: p.file,
        rev: JSON.stringify([p.assetId, p.inPoint, p.outPoint, p.loops, p.volume, p.envelope]),
      })),
    [placements],
  );
  // Per pixel column at the editor's zoom (C81B-R1S-03).
  const waveforms = useWaveforms(engine, clips, false, framePx(zoom));
  const sourceWave = useAssetWave(
    engine,
    selected && !selected.missing ? selected.assetId || null : null,
    secondPx(zoom),
  );
  // 07 §2.4: the selected sound's properties line; 07 §9.5: the clip indicator, its peak after gain past full scale.
  const sourceLine = sourceWave
    ? propertiesLine({ ...sourceWave.format, duration: sourceWave.duration })
    : '';
  const selectedWave = selected ? waveforms.get(selected.id) : undefined;
  const clipping = selectedWave !== undefined && clipsFullScale(selectedWave);
  const elementCanvas = useRef<HTMLCanvasElement | null>(null);
  const sourceCanvas = useRef<HTMLCanvasElement | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const elementWidth = useWidth(elementCanvas, open);
  const sourceWidth = useWidth(sourceCanvas, open);
  const sourceHeight = useFitHeight(rootRef, open);

  // ----- the two axes' scrolls (07 lines 388 and 421; C81B-R1S-02) ----------------------------------------------------
  const currentFrame = state?.currentFrame ?? 1;
  const pointer = state?.pointer ?? null;
  const frameExtent = frameContent(placements, currentFrame, zoom);
  const sourceExtent = sourceContent(sourceWave?.duration ?? null, selected, pointer, zoom);
  const [frameScrollHeld, setFrameScroll] = useState(0);
  const [sourceScrollHeld, setSourceScroll] = useState(0);
  const frameScroll = clampScroll(frameScrollHeld, frameExtent, elementWidth);
  const sourceScroll = clampScroll(sourceScrollHeld, sourceExtent, sourceWidth);
  const frameAxis = { zoom, scroll: frameScroll };
  const sourceAxis = { zoom, scroll: sourceScroll, height: sourceHeight };
  /** The geometry the follow effects and the wheel read (current at each effect: the effect below runs first; a follow
   *  chains on what an earlier follow of the same commit set, clamped). */
  const geo = useRef({ frameExtent, sourceExtent, elementWidth, sourceWidth, frameScroll, sourceScroll });
  useEffect(() => {
    geo.current = { frameExtent, sourceExtent, elementWidth, sourceWidth, frameScroll, sourceScroll };
  });
  const dragging = () => elementDragRef.current !== null || sourceDragRef.current !== null;
  // Following (never during a drag, whose points are in the axis it began in): the frame axis keeps the current frame
  // in view, then the selected placement when it changes or moves; the time axis the kept segment, then the pointer.
  useEffect(() => {
    if (dragging()) return;
    const g = geo.current;
    setFrameScroll((s) =>
      follow(clampScroll(s, g.frameExtent, g.elementWidth), ...frameSpan(currentFrame, zoom), g.elementWidth),
    );
  }, [currentFrame, zoom]);
  const selectedId = selected?.id ?? null;
  const selStart = selected?.startFrame ?? 0;
  const selStop = selected?.stopFrame ?? 0;
  const selIn = selected?.inPoint ?? 0;
  const selOut = selected?.outPoint ?? 0;
  useEffect(() => {
    if (selectedId === null || dragging()) return;
    const g = geo.current;
    const [x0] = frameSpan(selStart, zoom);
    const [, x1] = frameSpan(selStop, zoom);
    setFrameScroll((s) => follow(clampScroll(s, g.frameExtent, g.elementWidth), x0, x1, g.elementWidth));
  }, [selectedId, selStart, selStop, zoom]);
  useEffect(() => {
    if (selectedId === null || dragging()) return;
    const g = geo.current;
    setSourceScroll((s) =>
      follow(clampScroll(s, g.sourceExtent, g.sourceWidth), ...timeSpan(selIn, selOut, zoom), g.sourceWidth),
    );
  }, [selectedId, selIn, selOut, zoom]);
  useEffect(() => {
    if (pointer === null || dragging()) return;
    const g = geo.current;
    setSourceScroll((s) =>
      follow(
        clampScroll(s, g.sourceExtent, g.sourceWidth),
        ...timeSpan(pointer, pointer, zoom),
        g.sourceWidth,
      ),
    );
  }, [pointer, zoom]);
  // A horizontal wheel turn (or Shift with the wheel) over a canvas scrolls its axis; the listener is not passive, so
  // the turn is the axis's alone.
  useEffect(() => {
    const e1 = elementCanvas.current;
    const e2 = sourceCanvas.current;
    if (!e1 || !e2) return;
    const onElement = (e: WheelEvent) => {
      const g = geo.current;
      const dx = wheelPx(e, g.elementWidth);
      if (dx === 0 || dragging()) return;
      e.preventDefault();
      setFrameScroll(clampScroll(g.frameScroll + dx, g.frameExtent, g.elementWidth));
    };
    const onSource = (e: WheelEvent) => {
      const g = geo.current;
      const dx = wheelPx(e, g.sourceWidth);
      if (dx === 0 || dragging()) return;
      e.preventDefault();
      setSourceScroll(clampScroll(g.sourceScroll + dx, g.sourceExtent, g.sourceWidth));
    };
    e1.addEventListener('wheel', onElement, { passive: false });
    e2.addEventListener('wheel', onSource, { passive: false });
    return () => {
      e1.removeEventListener('wheel', onElement);
      e2.removeEventListener('wheel', onSource);
    };
  }, [open]);
  // The scrollbars show the held scrolls (a programmatic scroll answers with a scroll event of the same place).
  const frameBar = useRef<HTMLDivElement | null>(null);
  const sourceBar = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    for (const [bar, s] of [
      [frameBar.current, frameScroll],
      [sourceBar.current, sourceScroll],
    ] as const)
      if (bar && Math.abs(bar.scrollLeft - s) >= 1) bar.scrollLeft = s;
  });

  useCanvas(
    elementCanvas,
    (ctx, width) => {
      drawElement(
        ctx,
        {
          placements,
          selectedId: state?.selectedPlacementId ?? null,
          currentFrame: state?.currentFrame ?? 1,
          ghost: elementGhost,
          waveforms,
        },
        frameAxis,
        width,
        ELEMENT_HEIGHT,
      );
    },
    elementWidth,
    ELEMENT_HEIGHT,
  );
  useCanvas(
    sourceCanvas,
    (ctx, width) => {
      drawSource(
        ctx,
        {
          placement: selected,
          ghost: sourceGhost,
          duration: sourceWave?.duration ?? null,
          wave: sourceWave,
          pointer: sourceGhost?.pointer ?? state?.pointer ?? null,
        },
        sourceAxis,
        width,
      );
    },
    sourceWidth,
    sourceHeight,
  );

  // The drag keeps the pointer (a point dragged out of the panel removes it, 07 §9.5). A pointer the browser does not
  // know (a dispatched event) has no capture to take; the drag goes on without it, as the Timeline's do.
  const capture = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // No capturable pointer.
    }
  };
  const local = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const b = e.currentTarget.getBoundingClientRect();
    return { x: e.clientX - b.left, y: e.clientY - b.top };
  };

  // Escape aborts a drag (01 §6.1), as the Timeline's do.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || (!elementDragRef.current && !sourceDragRef.current)) return;
      elementDragRef.current = null;
      sourceDragRef.current = null;
      setElementGhost(null);
      setSourceGhost(null);
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, []);

  // A scrubbing drag sends each new position at once (07 §9.4: "plays the audio under it").
  const live = (commands: readonly Command[]) => {
    const key = JSON.stringify(commands);
    if (key === lastLive.current) return;
    lastLive.current = key;
    void send(commands);
  };

  const elementHandlers = {
    onPointerDown: (e: ReactPointerEvent<HTMLCanvasElement>) => {
      if (e.button !== 0 || !open) return;
      const at = local(e);
      capture(e);
      lastLive.current = '';
      elementDragRef.current = {
        target: elementTarget(frameAxis, placements, at.x, at.y),
        from: at,
        pointerId: e.pointerId,
      };
    },
    onPointerMove: (e: ReactPointerEvent<HTMLCanvasElement>) => {
      const d = elementDragRef.current;
      if (d?.pointerId !== e.pointerId) return;
      const r = elementDrag(frameAxis, placements, d.target, d.from.x, local(e).x);
      setElementGhost(r.ghost);
      if (state?.scrubbing === true && d.target.kind === 'ruler') live(r.commands);
    },
    onPointerUp: (e: ReactPointerEvent<HTMLCanvasElement>) => {
      const d = elementDragRef.current;
      if (d?.pointerId !== e.pointerId) return;
      elementDragRef.current = null;
      setElementGhost(null);
      void send(elementDrag(frameAxis, placements, d.target, d.from.x, local(e).x).commands);
    },
    onLostPointerCapture: () => {
      elementDragRef.current = null;
      setElementGhost(null);
    },
  };

  const sourceHandlers = {
    onPointerDown: (e: ReactPointerEvent<HTMLCanvasElement>) => {
      if (e.button !== 0 || !selected) return;
      const at = local(e);
      capture(e);
      lastLive.current = '';
      sourceDragRef.current = {
        target: sourceTarget(sourceAxis, selected, at.x, at.y),
        from: at,
        pointerId: e.pointerId,
      };
    },
    onPointerMove: (e: ReactPointerEvent<HTMLCanvasElement>) => {
      const d = sourceDragRef.current;
      if (d?.pointerId !== e.pointerId || !selected) return;
      const r = sourceDrag(sourceAxis, selected, d.target, d.from, local(e), e.shiftKey);
      setSourceGhost(r.ghost);
      if (state?.scrubbing === true && d.target.kind === 'pointer') live(r.commands);
    },
    onPointerUp: (e: ReactPointerEvent<HTMLCanvasElement>) => {
      const d = sourceDragRef.current;
      if (d?.pointerId !== e.pointerId || !selected) return;
      sourceDragRef.current = null;
      setSourceGhost(null);
      void send(sourceDrag(sourceAxis, selected, d.target, d.from, local(e), e.shiftKey).commands);
    },
    onLostPointerCapture: () => {
      sourceDragRef.current = null;
      setSourceGhost(null);
    },
  };

  // The waveform panel's context menu (07 §9.5): the fade presets and Remove Envelope.
  const fadeMenu: MenuGroup[] = selected
    ? [
        {
          items: [
            {
              id: 'soundEditor.fadeIn',
              label: 'Fade In',
              command: 'sound.fade.apply',
              params: { placementId: selected.id, type: 'in' },
            },
            {
              id: 'soundEditor.fadeOut',
              label: 'Fade Out',
              command: 'sound.fade.apply',
              params: { placementId: selected.id, type: 'out' },
            },
            {
              id: 'soundEditor.fadeInOut',
              label: 'Fade In and Out',
              command: 'sound.fade.apply',
              params: { placementId: selected.id, type: 'inOut' },
            },
            {
              id: 'soundEditor.removeEnvelope',
              label: 'Remove Envelope',
              command: 'sound.envelope.clear',
              params: { placementId: selected.id },
            },
          ],
        },
      ]
    : [];

  if (!open || elementId === null) {
    const ref: CommandRef | null =
      currentElement === null
        ? null
        : { commandId: 'sound.editor.open', params: { elementId: currentElement } };
    const facts = ref ? availability(ref) : undefined;
    return (
      <div
        className="panel-body sound-editor"
        data-tt-role="panel"
        data-tt-id="soundEditor"
        data-tt-label="Sound element editor"
      >
        <p className="panel-empty" data-tt-role="text" data-tt-id="soundEditor.empty">
          No sound element is being edited.
        </p>
        <button
          type="button"
          disabled={!ref || !enabledIn(facts)}
          {...(facts?.reason ? { title: facts.reason } : {})}
          data-tt-role="button"
          data-tt-id="soundEditor.editCurrent"
          data-tt-command="sound.editor.open"
          data-tt-params={JSON.stringify(ref?.params ?? {})}
          onClick={() => {
            if (ref) void actions.perform('sound.editor.open', ref.params);
          }}
        >
          Edit Current Sound
        </button>
      </div>
    );
  }

  const commanded = (id: string, label: string, command: string, params: Obj, extra?: () => void) => {
    const facts = availability({ commandId: command, params });
    return (
      <button
        type="button"
        disabled={!enabledIn(facts)}
        {...(facts?.reason ? { title: facts.reason } : {})}
        data-tt-role="button"
        data-tt-id={`soundEditor.${id}`}
        data-tt-command={command}
        data-tt-params={JSON.stringify(params)}
        onClick={() => {
          void actions.perform(command, params).then(() => extra?.());
        }}
      >
        {label}
      </button>
    );
  };
  // A transport's button: its availability from the plain reference (`sound.play {elementId}`), so a moving frame does
  // not ask again; the click sends the full parameters.
  const transport = (id: string, label: string, command: string, params: Obj, base: CommandRef) => {
    const facts = availability(base);
    return (
      <button
        type="button"
        disabled={!enabledIn(facts)}
        {...(facts?.reason ? { title: facts.reason } : {})}
        data-tt-role="button"
        data-tt-id={`soundEditor.${id}`}
        data-tt-command={command}
        data-tt-params={JSON.stringify(params)}
        onClick={() => {
          void actions.perform(command, params);
        }}
      >
        {label}
      </button>
    );
  };
  const stopRef: CommandRef = { commandId: 'sound.stop', params: {} };
  const playingElement = state.playing?.kind === 'element' ? state.playing : null;
  const playingSound = state.playing?.kind === 'placement' ? state.playing : null;
  const stateButton = (id: string, label: string, params: Obj) => (
    <button
      type="button"
      data-tt-role="button"
      data-tt-id={`soundEditor.${id}`}
      data-tt-command="sound.editor.state.set"
      data-tt-params={JSON.stringify(params)}
      onClick={() => {
        void actions.run('sound.editor.state.set', params);
      }}
    >
      {label}
    </button>
  );
  const frame = state.currentFrame;
  const firstFrame = selected?.startFrame ?? placements[0]?.startFrame ?? 1;
  const lastFrame = selected?.stopFrame ?? placements[placements.length - 1]?.stopFrame ?? 1;
  const sr = selected ? startRange(placements, index) : null;
  const tr = selected ? stopRange(placements, index) : null;
  const pid = selected?.id ?? '';
  const off = selected === null;

  return (
    <div
      ref={rootRef}
      className="panel-body sound-editor"
      data-tt-role="panel"
      data-tt-id="soundEditor"
      data-tt-label="Sound element editor"
    >
      <div className="field" data-tt-role="text" data-tt-id="soundEditor.element" data-tt-value={name}>
        {name}
        {state.dirty ? ' (edited)' : ''}
      </div>

      {/* 07 §9.2: the element panel (frame axis). */}
      <canvas
        ref={elementCanvas}
        className="sound-editor-canvas"
        style={{ width: '100%', height: ELEMENT_HEIGHT, touchAction: 'none' }}
        data-tt-role="canvas"
        data-tt-id="soundEditor.elementPanel"
        data-tt-label="Element panel"
        data-tt-value={shown}
        data-tt-scroll={String(frameScroll)}
        {...elementHandlers}
      />
      <div
        ref={frameBar}
        className="sound-editor-scroll"
        data-tt-role="group"
        data-tt-id="soundEditor.elementScroll"
        data-tt-label="Frame axis scroll"
        data-tt-value={String(Math.round(frameScroll))}
        onScroll={(e) => {
          if (!dragging()) setFrameScroll(e.currentTarget.scrollLeft);
        }}
      >
        <div style={{ width: frameExtent + TAIL, height: 1 }} />
      </div>
      <div className="field sound-editor-transport">
        {stateButton('first', 'First Frame', { currentFrame: firstFrame })}
        {stateButton('previous', 'Previous Frame', { currentFrame: Math.max(1, frame - 1) })}
        {playingElement
          ? transport('stop', 'Stop', 'sound.stop', { playbackId: playingElement.playbackId }, stopRef)
          : transport(
              'play',
              'Play',
              'sound.play',
              { elementId, fromFrame: frame, loop: state.loop },
              { commandId: 'sound.play', params: { elementId } },
            )}
        {stateButton('next', 'Next Frame', { currentFrame: frame + 1 })}
        {stateButton('last', 'Last Frame', { currentFrame: lastFrame })}
        <label>
          <input
            type="checkbox"
            checked={state.loop}
            data-tt-role="checkbox"
            data-tt-id="soundEditor.loop"
            data-tt-command="sound.editor.state.set"
            data-tt-params={JSON.stringify({ loop: !state.loop })}
            onChange={() => {
              void actions.run('sound.editor.state.set', { loop: !state.loop });
            }}
          />{' '}
          Loop
        </label>
      </div>
      <div className="field sound-editor-fields">
        <label>
          Start frame{' '}
          <NumericField
            id="soundEditor.startFrame"
            label="Start frame"
            value={selected?.startFrame ?? 1}
            range={sr ?? { min: 1, max: 1 }}
            step={1}
            disabled={off}
            command="sound.placement.move"
            params={{ placementId: pid, startFrame: selected?.startFrame ?? 1, onOverlap: 'clamp' }}
            onCommit={(v) =>
              actions.submitTyped('sound.placement.move', {
                placementId: pid,
                startFrame: v,
                onOverlap: 'clamp',
              })
            }
          />
        </label>
        <label>
          Stop frame{' '}
          <NumericField
            id="soundEditor.stopFrame"
            label="Stop frame"
            value={selected?.stopFrame ?? 1}
            range={tr ?? { min: 1, max: 1 }}
            step={1}
            disabled={off}
            command="sound.placement.trim"
            params={{ placementId: pid, stopFrame: selected?.stopFrame ?? 1 }}
            onCommit={(v) => actions.submitTyped('sound.placement.trim', { placementId: pid, stopFrame: v })}
          />
        </label>
        <span data-tt-role="text" data-tt-id="soundEditor.currentFrame" data-tt-value={String(frame)}>
          Current frame {frame}
        </span>
        <label>
          <input
            type="checkbox"
            checked={streamed}
            data-tt-role="checkbox"
            data-tt-id="soundEditor.streamed"
            data-tt-command="sound.element.streamed.set"
            data-tt-params={JSON.stringify({ elementId, enabled: !streamed })}
            onChange={() => {
              void actions.run('sound.element.streamed.set', { elementId, enabled: !streamed });
            }}
          />{' '}
          Streamed
        </label>
      </div>

      {/* 07 §9.3: the current-sound panel (source-time axis). */}
      <div className="field" data-tt-role="text" data-tt-id="soundEditor.currentSound">
        {selected
          ? `${selected.file} — ${selected.missing ? 'missing' : sourceLine || '…'}`
          : 'No placement selected.'}
      </div>
      <canvas
        ref={sourceCanvas}
        className="sound-editor-canvas"
        style={{ width: '100%', height: sourceHeight, touchAction: 'none' }}
        data-tt-role="canvas"
        data-tt-id="soundEditor.sourcePanel"
        data-tt-label="Current-sound panel"
        data-tt-value={shown}
        data-tt-scroll={String(sourceScroll)}
        {...sourceHandlers}
        onContextMenu={(e) => {
          e.preventDefault();
          if (selected) setMenu(menuAt(e));
        }}
      />
      <div
        ref={sourceBar}
        className="sound-editor-scroll"
        data-tt-role="group"
        data-tt-id="soundEditor.sourceScroll"
        data-tt-label="Time axis scroll"
        data-tt-value={String(Math.round(sourceScroll))}
        onScroll={(e) => {
          if (!dragging()) setSourceScroll(e.currentTarget.scrollLeft);
        }}
      >
        <div style={{ width: sourceExtent + TAIL, height: 1 }} />
      </div>
      <div className="field sound-editor-transport">
        {/* 07 §9.3: Rewind puts the pointer at the in-point; play/stop plays this placement from the pointer. */}
        {selected ? stateButton('rewind', 'Rewind', { pointer: selected.inPoint }) : null}
        {selected && playingSound
          ? transport(
              'stopSound',
              'Stop Sound',
              'sound.stop',
              { playbackId: playingSound.playbackId },
              stopRef,
            )
          : null}
        {selected && !playingSound
          ? transport(
              'playSound',
              'Play Sound',
              'sound.play',
              { placementId: selected.id, fromFrame: state.pointerFrame ?? selected.startFrame },
              { commandId: 'sound.play', params: { placementId: selected.id } },
            )
          : null}
        {selected && state.pointer !== null ? (
          <span data-tt-role="text" data-tt-id="soundEditor.pointer" data-tt-value={state.pointer.toFixed(3)}>
            {state.pointer.toFixed(3)} s
          </span>
        ) : null}
      </div>
      <div className="field sound-editor-fields">
        <label>
          Start time{' '}
          <NumericField
            id="soundEditor.inPoint"
            label="Start time"
            value={selected?.inPoint ?? 0}
            range={{ min: 0, max: Math.max(0, (selected?.outPoint ?? 0) - 0.001) }}
            step={0.001}
            disabled={off}
            command="sound.placement.set"
            params={{ placementId: pid, inPoint: selected?.inPoint ?? 0 }}
            format={(v) => v.toFixed(3)}
            onCommit={(v) => actions.submitTyped('sound.placement.set', { placementId: pid, inPoint: v })}
          />
        </label>
        <label>
          Stop time{' '}
          <NumericField
            id="soundEditor.outPoint"
            label="Stop time"
            value={selected?.outPoint ?? 0}
            range={{ min: (selected?.inPoint ?? 0) + 0.001, max: Number.MAX_SAFE_INTEGER }}
            step={0.001}
            disabled={off}
            command="sound.placement.set"
            params={{ placementId: pid, outPoint: selected?.outPoint ?? 0 }}
            format={(v) => v.toFixed(3)}
            onCommit={(v) => actions.submitTyped('sound.placement.set', { placementId: pid, outPoint: v })}
          />
        </label>
        <label>
          Loop count{' '}
          <NumericField
            id="soundEditor.loops"
            label="Loop count"
            value={selected?.loops ?? 1}
            range={{ min: 1, max: 10000 }}
            step={1}
            disabled={off}
            command="sound.placement.set"
            params={{ placementId: pid, loops: selected?.loops ?? 1 }}
            onCommit={(v) => actions.submitTyped('sound.placement.set', { placementId: pid, loops: v })}
          />
        </label>
        <label>
          Volume{' '}
          <NumericField
            id="soundEditor.volume"
            label="Volume"
            value={selected?.volume ?? 0}
            range={{ min: -50, max: 50 }}
            step={1}
            disabled={off}
            command="sound.placement.set"
            params={{ placementId: pid, volume: selected?.volume ?? 0 }}
            onCommit={(v) => actions.submitTyped('sound.placement.set', { placementId: pid, volume: v })}
          />
        </label>
        {clipping && (
          <span
            className="sound-editor-clip"
            style={{ color: '#ff5a5a', fontWeight: 'bold' }}
            data-tt-role="text"
            data-tt-id="soundEditor.clip"
            title="The placement's peak after its volume and envelope passes full scale"
          >
            Clip
          </span>
        )}
      </div>

      {/* 07 §9.4: zoom and scrubbing. */}
      <div className="field">
        <label>
          Zoom{' '}
          <NumericField
            id="soundEditor.zoom"
            label="Zoom"
            value={zoom}
            range={{ min: 0, max: 100 }}
            step={5}
            command="sound.editor.state.set"
            params={{ zoom }}
            onCommit={(v) => actions.submitTyped('sound.editor.state.set', { zoom: v })}
          />
        </label>{' '}
        <label>
          <input
            type="checkbox"
            checked={state.scrubbing}
            data-tt-role="checkbox"
            data-tt-id="soundEditor.scrubbing"
            data-tt-command="sound.editor.state.set"
            data-tt-params={JSON.stringify({ scrubbing: !state.scrubbing })}
            onChange={() => {
              void actions.run('sound.editor.state.set', { scrubbing: !state.scrubbing });
            }}
          />{' '}
          Scrubbing
        </label>
      </div>

      {/* 07 §9.6: the lip-sync area is C8.2b's. */}
      <p className="hint" data-tt-role="text" data-tt-id="soundEditor.lipSyncOwner">
        The lip-sync area arrives with M8 C8.2b.
      </p>

      {/* 07 §9.7 and §9.1: import, delete, OK and Cancel. */}
      <div className="field sound-editor-actions">
        {/* 07 §9.7 and §4.2 rule 3: at the editor's current frame, else the first free frame after it. */}
        {transport(
          'import',
          'Import…',
          'sound.import',
          { elementId, frame: state.currentFrame, onOverlap: 'nextFree' },
          { commandId: 'sound.import', params: { elementId } },
        )}
        {selected ? (
          commanded('delete', 'Delete', 'sound.placement.remove', { placementId: selected.id })
        ) : (
          <button type="button" disabled data-tt-role="button" data-tt-id="soundEditor.delete">
            Delete
          </button>
        )}
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="soundEditor.ok"
          data-tt-command="sound.editor.close"
          data-tt-params={JSON.stringify({ commit: true })}
          onClick={() => {
            void actions.perform('sound.editor.close', { commit: true });
          }}
        >
          OK
        </button>
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="soundEditor.cancel"
          data-tt-command="sound.editor.close"
          data-tt-params={JSON.stringify({ commit: false })}
          onClick={() => {
            if (state.dirty) setClosing(true);
            else void actions.perform('sound.editor.close', { commit: false });
          }}
        >
          Cancel
        </button>
      </div>
      {closing && (
        <div
          role="alertdialog"
          className="inline-confirm"
          data-tt-role="dialog"
          data-tt-id="soundEditor.discard"
          aria-label="Discard changes"
        >
          <p>Discard changes to {name}?</p>
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="soundEditor.discard.keep"
            autoFocus
            onClick={() => {
              setClosing(false);
            }}
          >
            Keep Editing
          </button>
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="soundEditor.discard.discard"
            data-tt-command="sound.editor.close"
            data-tt-params={JSON.stringify({ commit: false })}
            onClick={() => {
              setClosing(false);
              void actions.perform('sound.editor.close', { commit: false });
            }}
          >
            Discard
          </button>
        </div>
      )}
      {menu && (
        <ContextMenu
          id="soundEditor.contextMenu"
          label="Sound"
          at={menu}
          groups={fadeMenu}
          onClose={() => {
            setMenu(null);
          }}
        />
      )}
    </div>
  );
}
