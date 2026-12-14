// The colour editor's one owner of the pending value (M7 design note 3 §4.2; ruling G-5, the reduced form).
//
// The window holds the target (from the host at mount, then from `shell.colourEditor`), the swatch as last read, the
// base value (the target style's value at the last read or commit, in the kernel's form) and the pending value. Every
// change of the pending value is relayed to every window (`colour_preview`), where the canvases draw it; nothing is
// written to the kernel until a commit. Notices, commits and reads run one at a time, in arrival order, on one chain,
// so a commit's answer is in before a change event's re-read compares (the editor's own commit then never drops an edit
// made after it).
//
// - Condition 2: `{open: false, commit: true}` commits what is shown, then relays `null`; `commit: false` relays `null`
//   only; either way the window tells the host it is done. A re-target commits first, as closing does.
// - Condition 3: a change event naming the target re-reads it; when the target style's value is no longer the base
//   value, the pending edit is dropped with a line. A change that leaves the value as it was (a rename, this window's
//   own commit) keeps it.
// - Condition 4: undo and redo are document changes and reach the editor only through condition 3.
// - The scene's style for the target's palette changing (another scene, or `colour.sceneStyle.changed`): the pending
//   value is committed to its own style, then the kernel is asked to open the editor again, so it follows the style the
//   scene now uses (design note 3 §4.2).
import { useCallback, useEffect, useRef, useState } from 'react';

import { colourEditorTargetOf, type ColourEditorTarget } from '../ipc';
import { useActions } from '../shell/actionsApi';
import { useShell } from '../state/context';
import { editValueOf, keepIndices, sameValue, wireValue, type EditValue } from './editorModel';

export interface EditedSwatch {
  readonly colourId: string;
  readonly name: string;
  readonly kind: 'solid' | 'linearGradient' | 'radialGradient' | 'texture';
  readonly deformable: boolean;
}

export interface ColourEditorState {
  readonly target: ColourEditorTarget | null;
  readonly swatch: EditedSwatch | null;
  /** The target style's value at the last read or commit. */
  readonly base: EditValue | null;
  /** The edit not yet committed, or `null`. */
  readonly pending: EditValue | null;
  /** The line the editor shows (an edit dropped, the colour deleted), or `null`. */
  readonly line: string | null;
}

export const DROPPED_LINE = 'The colour was changed elsewhere; your edit was dropped.';
export const DELETED_LINE = 'The colour was deleted.';

const EMPTY: ColourEditorState = { target: null, swatch: null, base: null, pending: null, line: null };

function swatchOf(v: unknown): (EditedSwatch & { values: Record<string, unknown> }) | null {
  if (typeof v !== 'object' || v === null) return null;
  const s = (v as Record<string, unknown>)['swatch'];
  if (typeof s !== 'object' || s === null) return null;
  const o = s as Record<string, unknown>;
  const kind = o['kind'];
  const values = o['values'];
  if (
    typeof o['colourId'] !== 'string' ||
    typeof o['name'] !== 'string' ||
    (kind !== 'solid' && kind !== 'linearGradient' && kind !== 'radialGradient' && kind !== 'texture') ||
    typeof values !== 'object' ||
    values === null
  )
    return null;
  return {
    colourId: o['colourId'],
    name: o['name'],
    kind,
    deformable: o['deformable'] === true,
    values: values as Record<string, unknown>,
  };
}

const sameTarget = (a: ColourEditorTarget | null, b: ColourEditorTarget | null) =>
  a?.paletteId === b?.paletteId && a?.colourId === b?.colourId && a?.styleId === b?.styleId;

export interface ColourEditorApi extends ColourEditorState {
  /** A control changed the value: it becomes the pending value and is relayed. */
  edit(v: EditValue): void;
  /** Runs `work` on the chain after committing the pending value (a kind switch changes every style at once). */
  afterCommit(work: () => Promise<unknown>): void;
}

export function useColourEditor(): ColourEditorApi {
  const { engine } = useShell();
  const actions = useActions();
  const [state, setState] = useState<ColourEditorState>(EMPTY);
  const st = useRef<ColourEditorState>(EMPTY);
  const set = useCallback((patch: Partial<ColourEditorState>) => {
    st.current = { ...st.current, ...patch };
    setState(st.current);
  }, []);
  const chain = useRef<Promise<unknown>>(Promise.resolve());
  const enqueue = useCallback((work: () => Promise<unknown>) => {
    chain.current = chain.current.then(work).catch(() => undefined);
  }, []);
  // The latest relay waits for the next frame: a drag relays at most once a frame.
  const frame = useRef<{ id: number | null; value: EditValue | null }>({ id: null, value: null });

  const relayNow = useCallback(
    (value: EditValue | null) => {
      const t = st.current.target;
      if (frame.current.id !== null) cancelAnimationFrame(frame.current.id);
      frame.current = { id: null, value: null };
      if (!t) return Promise.resolve();
      return (
        engine.colourPreview?.({
          colourId: t.colourId,
          styleId: t.styleId,
          value: value === null ? null : wireValue(value),
        }) ?? Promise.resolve()
      ).catch(() => undefined);
    },
    [engine],
  );

  const read = useCallback(async () => {
    const t = st.current.target;
    if (!t) return;
    const env = await engine.run('colour.swatch.get', { colourId: t.colourId }).done;
    if (!sameTarget(t, st.current.target) || env.status !== 'ok') return;
    const s = swatchOf(env.result);
    if (!s) return;
    const value = keepIndices(editValueOf(s.values[t.styleId]), st.current.base);
    const swatch: EditedSwatch = {
      colourId: s.colourId,
      name: s.name,
      kind: s.kind,
      deformable: s.deformable,
    };
    if (st.current.base !== null && !sameValue(value, st.current.base) && st.current.pending !== null) {
      set({ swatch, base: value, pending: null, line: DROPPED_LINE });
      await relayNow(null);
      return;
    }
    set({ swatch, base: value });
  }, [engine, relayNow, set]);

  const commit = useCallback(async () => {
    const t = st.current.target;
    const sent = st.current.pending;
    if (!t || sent === null) return;
    const env = await actions.run('colour.swatch.set', {
      colourId: t.colourId,
      styleId: t.styleId,
      ...wireValue(sent),
    });
    const still = st.current.pending === sent;
    if (env.status === 'ok') {
      const s = swatchOf(env.result);
      const base = s ? keepIndices(editValueOf(s.values[t.styleId]), sent) : st.current.base;
      set(still ? { base, pending: null } : { base });
    } else if (still) {
      // Refused (the message is shown by `run`): the committed value is drawn again.
      set({ pending: null });
    }
    if (still) await relayNow(null);
  }, [actions, relayNow, set]);

  const retarget = useCallback(
    async (t: ColourEditorTarget) => {
      if (sameTarget(t, st.current.target)) return;
      await commit();
      await relayNow(null);
      set({ ...EMPTY, target: t });
      await read();
    },
    [commit, read, relayNow, set],
  );

  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        const p = (typeof e.payload === 'object' && e.payload !== null ? e.payload : {}) as Record<
          string,
          unknown
        >;
        const t = st.current.target;
        switch (e.name) {
          case 'shell.colourEditor': {
            if (p['open'] === true) {
              const next = colourEditorTargetOf(p);
              if (next) enqueue(() => retarget(next));
              return;
            }
            enqueue(async () => {
              if (p['commit'] === true) await commit();
              else if (st.current.pending !== null) set({ pending: null });
              await relayNow(null);
              set({ ...EMPTY, line: typeof p['deleted'] === 'string' ? DELETED_LINE : null });
              await engine.colourEditorDone?.();
            });
            return;
          }
          case 'colour.swatch.changed':
            if (t && p['colourId'] === t.colourId) enqueue(read);
            return;
          case 'colour.style.changed':
          case 'colour.palette.changed':
            if (t && p['paletteId'] === t.paletteId) enqueue(read);
            return;
          case 'colour.sceneStyle.changed':
            if (t && p['paletteId'] === t.paletteId) enqueue(() => follow(t));
            return;
          case 'app.state.changed': {
            const changed = Array.isArray(p['changed']) ? (p['changed'] as unknown[]) : [];
            if (t && changed.includes('scene')) enqueue(() => follow(t));
            return;
          }
          default:
            return;
        }
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Subscribed: the target as the host holds it now (a re-target before the subscription is not lost).
        enqueue(async () => {
          const t = (await engine.colourEditorTarget?.()) ?? null;
          if (t) await retarget(t);
        });
      });
    /** The scene's style for the palette may have changed: commit to the style the edit was made in, then let the
     *  kernel re-target the editor (its notice is a no-op when the style is the same). */
    async function follow(t: ColourEditorTarget) {
      await commit();
      if (sameTarget(t, st.current.target)) await actions.run('colour.editor.open', { colourId: t.colourId });
    }
    return () => {
      stopped = true;
      off?.();
    };
  }, [actions, commit, engine, enqueue, read, relayNow, retarget, set]);

  const edit = useCallback(
    (v: EditValue) => {
      if (!st.current.target) return;
      if (sameValue(v, st.current.base)) {
        // Back to the committed value (a stop dragged back, a cancelled gesture): no edit is left to commit, so a
        // change that comes to nothing makes no step.
        const shown = st.current.pending !== null || frame.current.id !== null;
        set({ pending: null, line: null });
        if (shown) void relayNow(null);
        return;
      }
      set({ pending: v, line: null });
      frame.current.value = v;
      frame.current.id ??= requestAnimationFrame(() => {
        const value = frame.current.value;
        frame.current.id = null;
        if (value !== null) void relayNow(value);
      });
    },
    [relayNow, set],
  );

  const afterCommit = useCallback(
    (work: () => Promise<unknown>) => {
      enqueue(async () => {
        await commit();
        await work();
        await read();
      });
    },
    [commit, enqueue, read],
  );

  return { ...state, edit, afterCommit };
}
