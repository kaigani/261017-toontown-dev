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
// - Refused on the way out (ruling G-34 item 3): a commit the kernel refuses while the editor closes or moves on is
//   dropped, and the main window says so with the swatch's name: what this window shows then is not seen.
// - Condition 3: a change event naming the target re-reads it; when the target style's value is no longer the base
//   value, the pending edit is dropped with a line. A change that leaves the value as it was (a rename, this window's
//   own commit) keeps it.
// - One step (ruling C71B-R1B-03; 03 lines 424-425): the name and the Deformable flag are pending with the value, so one
//   session is one `colour.swatch.set`, and Cancel leaves all three as they were. A name is checked with a dry run as it
//   is left; a refused one is never sent, and OK keeps the editor open on it.
// - A kind switch is committed at once, so the artwork shows it (every style is converted, and a gradient needs its
//   mappings). The kernel joins the person's commits of one session into one step. Cancel sends the swatch as the
//   session found it, which takes that step away again; a swatch changed by others meanwhile is left as they made it
//   (ruling G-28 item 2; design note 3 §4.2).
// - The editor follows the swatch selected in the panel or a view (C71B-R1B-02): the kernel moves the target and says so
//   in `shell.colourEditor`, as for any re-target.
// - Condition 4: undo and redo are document changes and reach the editor only through condition 3.
// - The scene's style for the target's palette changing (another scene, or another style) is a re-target too: the pending
//   value is committed to its own style, then the editor shows the one the scene now uses (design note 3 §4.2).
import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';

import { colourEditorTargetOf, type ColourEditorTarget, type RefusedPart } from '../ipc';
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
  /** The value the swatch had when the editor last targeted it: what the previous chip shows and goes back to (03
   *  lines 474 and 488-489). A change of the swatch's kind starts it anew: the old kind's value no longer fits. */
  readonly opened: EditValue | null;
  /** The edit not yet committed, or `null`. */
  readonly pending: EditValue | null;
  /** The name being typed, or `null`: the swatch's own. */
  readonly name: string | null;
  /** Why the kernel does not take that name, or `null`. */
  readonly nameRefusal: string | null;
  /** The Deformable flag not yet committed, or `null`. */
  readonly deformable: boolean | null;
  /** The line the editor shows (an edit dropped, the colour deleted), or `null`. */
  readonly line: string | null;
}

export const DROPPED_LINE = 'The colour was changed elsewhere; your edit was dropped.';
export const DELETED_LINE = 'The colour was deleted.';

/** The one edit of a session: the value, the name and the flag (03 lines 424-425). */
const NO_EDIT = { pending: null, name: null, nameRefusal: null, deformable: null } as const;

const EMPTY: ColourEditorState = {
  target: null,
  swatch: null,
  base: null,
  opened: null,
  pending: null,
  name: null,
  nameRefusal: null,
  deformable: null,
  line: null,
};

type WholeSwatch = EditedSwatch & { values: Record<string, unknown> };

/** Everything a session can change, as text: two reads of one swatch compare equal. */
function stateOf(s: WholeSwatch): string {
  const values = Object.keys(s.values)
    .sort()
    .map((k) => {
      const v = editValueOf(s.values[k]);
      return [k, v === null ? null : wireValue(v)];
    });
  return JSON.stringify([s.name, s.kind, s.deformable, values]);
}

/** The `colour.swatch.set` that puts a swatch back as it was: its kind, then every style's value. */
function asItWas(s: WholeSwatch): Record<string, unknown> {
  const values: Record<string, unknown> = {};
  for (const [k, raw] of Object.entries(s.values)) {
    const v = editValueOf(raw);
    if (v) values[k] = wireValue(v);
  }
  return { colourId: s.colourId, name: s.name, kind: s.kind, deformable: s.deformable, values };
}

function swatchOf(v: unknown): WholeSwatch | null {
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
  a?.paletteId === b?.paletteId &&
  a?.colourId === b?.colourId &&
  a?.styleId === b?.styleId &&
  a?.session === b?.session;

export type FormCommit = () => Promise<string | null>;

export interface ColourEditorApi extends ColourEditorState {
  /** A control changed the value: it becomes the pending value and is relayed. */
  edit(v: EditValue): void;
  /** Goes back to the value the swatch had when the editor last targeted it, and leaves no edit pending (the previous
   *  chip; ruling G-25 item 6). */
  revert(): void;
  /** Switches the swatch's kind, for every style at once: the pending edit is committed first. */
  switchKind(kind: EditedSwatch['kind']): void;
  /** Whether the editor may close with its edit: false while the typed name is refused. */
  mayAccept(): Promise<boolean>;
  /** The name as typed; `null` goes back to the swatch's. */
  typeName(text: string | null): void;
  /** The name was left or entered: the kernel says whether it takes it. */
  checkName(): void;
  setDeformable(on: boolean): void;
  /** The texture page's own commit, sent when the editor closes or moves on: its form is this editor's pending edit
   *  while it is shown. Answers why the form was not kept, or `null`. */
  readonly formCommitRef: RefObject<FormCommit | null>;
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

  // The swatch as last read or committed, and what this session has committed of it: as the session found it, and as it
  // left it (`stateOf`).
  const whole = useRef<WholeSwatch | null>(null);
  const session = useRef<{ was: WholeSwatch; left: string } | null>(null);

  /** One `colour.swatch.set` of the session, whose number goes with it: the kernel joins it to that session's step and
   *  to no other, however late it comes (ruling G-34 item 1). */
  const send = useCallback(
    async (params: Record<string, unknown>, refused?: (message: string) => Promise<void>) => {
      const before = whole.current;
      const env = await actions.run('colour.swatch.set', params, () => refused !== undefined, {
        editorSession: st.current.target?.session ?? null,
      });
      if (env.status !== 'ok') await refused?.(env.error?.message ?? 'the engine gave no reason');
      const s = env.status === 'ok' ? swatchOf(env.result) : null;
      if (s && before) {
        whole.current = s;
        session.current = { was: session.current?.was ?? before, left: stateOf(s) };
      }
      return s;
    },
    [actions],
  );

  /** Tells the main window what was not kept of the edit of the swatch being left. */
  const tell = useCallback(
    (part: RefusedPart) => async (message: string) => {
      const name = st.current.swatch?.name ?? '';
      await engine.colourEditorRefused?.({ name, part, message }).catch(() => undefined);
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
    whole.current = s;
    // Changed by someone else, or undone: what the session committed is no longer there to take back.
    if (session.current !== null && session.current.left !== stateOf(s)) session.current = null;
    const value = keepIndices(editValueOf(s.values[t.styleId]), st.current.base);
    const swatch: EditedSwatch = {
      colourId: s.colourId,
      name: s.name,
      kind: s.kind,
      deformable: s.deformable,
    };
    const opened =
      st.current.opened === null || st.current.swatch?.kind !== s.kind ? value : st.current.opened;
    const was = st.current;
    const dropped =
      (was.pending !== null && was.base !== null && !sameValue(value, was.base)) ||
      (was.name !== null && was.swatch !== null && was.swatch.name !== s.name) ||
      (was.deformable !== null && was.swatch !== null && was.swatch.deformable !== s.deformable);
    if (dropped) {
      set({ swatch, base: value, opened, ...NO_EDIT, line: DROPPED_LINE });
      await relayNow(null);
      return;
    }
    set({ swatch, base: value, opened });
  }, [engine, relayNow, set]);

  /** The typed name as the kernel judges it: a dry run, so a name the editor cannot keep is told while it is open. */
  const judgeName = useCallback(async () => {
    const { target: t, name, swatch } = st.current;
    if (!t || name === null || name === swatch?.name) return;
    const env = await engine.run('colour.swatch.set', { colourId: t.colourId, name }, { dryRun: true }).done;
    if (st.current.name !== name || !sameTarget(t, st.current.target)) return;
    set({ nameRefusal: env.status === 'ok' ? null : (env.error?.message ?? 'The name was not accepted.') });
  }, [engine, set]);

  const formCommitRef = useRef<FormCommit | null>(null);

  /** Commits what is pending; `leaving`: the editor is closing or moving on, so a refusal is the main window's to show. */
  const commit = useCallback(
    async (leaving = false) => {
      if (leaving) {
        const form = (await formCommitRef.current?.()) ?? null;
        if (form !== null) await tell('edit')(form);
      }
      await judgeName();
      const { target: t, pending: sent, name: typed, deformable: flag, swatch, nameRefusal } = st.current;
      if (!t) return;
      if (leaving && typed !== null && nameRefusal !== null) await tell('name')(nameRefusal);
      const name = typed !== null && typed !== swatch?.name && nameRefusal === null ? typed : null;
      if (sent === null && name === null && flag === null) {
        // A refused name, or one typed back: the swatch keeps its own.
        if (typed !== null) set({ name: null, nameRefusal: null });
        return;
      }
      const s = await send(
        {
          colourId: t.colourId,
          ...(sent === null ? {} : { styleId: t.styleId, ...wireValue(sent) }),
          ...(name === null ? {} : { name }),
          ...(flag === null ? {} : { deformable: flag }),
        },
        leaving ? tell('edit') : undefined,
      );
      // What was changed again while the answer was on its way is a newer edit and stays.
      const still = st.current.pending === sent;
      const patch: { -readonly [K in keyof ColourEditorState]?: ColourEditorState[K] } = {};
      if (still) patch.pending = null;
      if (st.current.name === typed) Object.assign(patch, { name: null, nameRefusal: null });
      if (st.current.deformable === flag) patch.deformable = null;
      if (s) {
        patch.swatch = { colourId: s.colourId, name: s.name, kind: s.kind, deformable: s.deformable };
        patch.base = keepIndices(editValueOf(s.values[t.styleId]), sent ?? st.current.base);
      }
      // Refused (the message is shown by `run`, or by the main window when leaving): the committed value is drawn again.
      set(patch);
      if (still && sent !== null) await relayNow(null);
    },
    [judgeName, relayNow, send, set, tell],
  );

  /** Cancel: the pending edit goes, and what the session committed is taken back (03 lines 488-489). */
  const cancel = useCallback(async () => {
    set(NO_EDIT);
    const found = () => session.current?.was ?? null;
    if (found() === null) return;
    // The swatch as it is now: a change by others whose event is still on its way is not overwritten.
    await read();
    const was = found();
    if (was !== null) await send(asItWas(was), tell('cancel'));
    session.current = null;
  }, [read, send, set, tell]);

  const retarget = useCallback(
    async (t: ColourEditorTarget) => {
      if (sameTarget(t, st.current.target)) return;
      await commit(true);
      await relayNow(null);
      whole.current = null;
      session.current = null;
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
              if (p['commit'] === true) await commit(true);
              else if (typeof p['deleted'] === 'string') set(NO_EDIT);
              else await cancel();
              await relayNow(null);
              whole.current = null;
              session.current = null;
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
    return () => {
      stopped = true;
      off?.();
    };
  }, [cancel, commit, engine, enqueue, read, relayNow, retarget, set]);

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

  const revert = useCallback(() => {
    const was = st.current.opened;
    if (was === null) return;
    edit(was);
    // The swatch was changed and committed meanwhile (by an agent, or by an edit this window committed): going back is
    // then a change of its own, committed at once.
    if (st.current.pending !== null) enqueue(() => commit());
  }, [commit, edit, enqueue]);

  const switchKind = useCallback(
    (kind: EditedSwatch['kind']) => {
      enqueue(async () => {
        await commit();
        // An edit made while that commit was out is committed too: the old kind's value does not fit the new one.
        if (st.current.pending !== null) await commit();
        const t = st.current.target;
        if (t) await send({ colourId: t.colourId, kind });
        await read();
      });
    },
    [commit, enqueue, read, send],
  );

  const mayAccept = useCallback(async () => {
    enqueue(judgeName);
    await chain.current;
    return st.current.nameRefusal === null;
  }, [enqueue, judgeName]);

  const typeName = useCallback(
    (text: string | null) => {
      if (st.current.target) set({ name: text, nameRefusal: null, line: null });
    },
    [set],
  );
  const checkName = useCallback(() => {
    enqueue(judgeName);
  }, [enqueue, judgeName]);
  const setDeformable = useCallback(
    (on: boolean) => {
      const { target, swatch } = st.current;
      if (target && swatch) set({ deformable: on === swatch.deformable ? null : on, line: null });
    },
    [set],
  );

  return {
    ...state,
    edit,
    revert,
    switchKind,
    mayAccept,
    typeName,
    checkName,
    setDeformable,
    formCommitRef,
  };
}
