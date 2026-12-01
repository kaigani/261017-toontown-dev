// The shell services context and the hooks that read the mirror store.
import { createContext, useCallback, useContext, useSyncExternalStore } from 'react';

import type { EngineApi, Envelope, RunOptions } from '../ipc';
import type { SliceName, Store, StoreState } from './store';

export interface ShellServices {
  readonly engine: EngineApi;
  readonly store: Store;
  /** Runs a command as the user and returns its envelope. */
  readonly run: (
    command: string,
    params?: Record<string, unknown>,
    options?: RunOptions,
  ) => Promise<Envelope>;
}

export const ShellContext = createContext<ShellServices | null>(null);

export function useShell(): ShellServices {
  const s = useContext(ShellContext);
  if (!s) throw new Error('useShell outside ShellProvider');
  return s;
}

export function useStoreState(): StoreState {
  const { store } = useShell();
  const subscribe = useCallback((l: () => void) => store.subscribe(l), [store]);
  const get = useCallback(() => store.getState(), [store]);
  return useSyncExternalStore(subscribe, get, get);
}

/** One value read from the mirror store: the component re-renders only when that value changes (`Object.is`), not on
 *  every change of the store. A playback frame changes the app state at every frame; a control that shows something
 *  else (a dock tab's title shows the scene's name) must not render for it (the C5.1b rule: playback costs nothing
 *  outside the panels that show the frame; M5 C5.2b round 1). Select a primitive or a reference the store keeps. */
export function useStoreValue<T>(select: (s: StoreState) => T): T {
  const { store } = useShell();
  const subscribe = useCallback((l: () => void) => store.subscribe(l), [store]);
  const get = () => select(store.getState());
  return useSyncExternalStore(subscribe, get, get);
}

/** A slice of the mirror store (the shapes are the commands' result schemas; see state/types.ts). The component renders
 *  when that slice changes, not at every store change (ruling E-84 item 3; the store keeps a slice's reference while its
 *  content is unchanged). A slice that changes at every playback frame (the app state) is read narrowly instead, with
 *  `useStoreValue` and a selector (`state/selectors.ts`). */
export function useSlice(name: SliceName): unknown {
  return useStoreValue((s) => s.slices[name]);
}
