// A surface's command references and the kernel's availability of each (ruling O-10; C43B-R1S-09): the surface
// registers its references with the shared store under its own owner, and reads the answers from the `availability`
// slice. Until the kernel has answered, a reference has no answer and its control is disabled (the safe default).

import { useCallback, useEffect, useId, useMemo, useSyncExternalStore } from 'react';

import { useShell } from '../state/context';
import type { Store } from '../state/store';
import { refKey, type Availability, type CommandRef } from './availability';

type Answers = Readonly<Record<string, Availability>>;
const NONE: Answers = {};
const answersOf = (store: Store): Answers =>
  (store.getState().slices.availability as Answers | undefined) ?? NONE;

/** Reads the answers of `keys`: the same object until one of them changes, whatever the other surfaces' answers do. */
function readerOf(store: Store, keys: readonly string[]): () => { readonly map: Answers } {
  let last = { map: answersOf(store) };
  return () => {
    const map = answersOf(store);
    if (map !== last.map && keys.some((k) => map[k] !== last.map[k])) last = { map };
    return last;
  };
}

/** The surface renders when an answer of its own references changes, not for another surface's: a page that follows the
 *  played frame asks about new references while the toolbars beside it show the same (ruling E-84 item 3). Look up only references
 *  that were passed: another one's answer may be an old one. */
export function useAvailability(refs: readonly CommandRef[]): (ref: CommandRef) => Availability | undefined {
  const { store } = useShell();
  const owner = useId();
  useEffect(() => {
    store.watch(refs, owner);
  }, [store, owner, refs]);
  useEffect(
    () => () => {
      store.watch([], owner);
    },
    [store, owner],
  );
  const subscribe = useCallback((l: () => void) => store.subscribe(l), [store]);
  const read = useMemo(() => readerOf(store, refs.map(refKey)), [store, refs]);
  const { map } = useSyncExternalStore(subscribe, read, read);
  return (ref) => map[refKey(ref)];
}

/** Whether the kernel has said this reference can run now. */
export const enabledIn = (answer: Availability | undefined): boolean => answer?.enabled === true;
