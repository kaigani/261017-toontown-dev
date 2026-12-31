// The actions provider (M4 C4.1): exposes the action router and shows Cancel for a long-running action's request, with
// the progress of its preparation when it has one (F-134; M8 C8.1b: a sound import's file read and decoded).
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import type { ShellServices } from '../state/context';
import type { AppState } from '../state/types';
import { ActionsContext, type ActionsApi, type Busy } from './actionsApi';
import { useDialogs } from './dialogsApi';
import { makeActions } from './makeActions';
import { useMessages } from './messagesApi';

/** How often the busy window asks for its request's progress. */
const PROGRESS_POLL_MS = 100;

/** The busy request's progress bar: shown once the host tells a fraction, asked again every 100 ms. */
function BusyProgress({ services, token }: { services: ShellServices; token: string }) {
  const [fraction, setFraction] = useState<number | null>(null);
  useEffect(() => {
    const ask = services.engine.requestProgress?.bind(services.engine);
    if (!ask) return;
    let stopped = false;
    let timer = 0;
    const tick = () => {
      void ask(token)
        .then((f) => {
          if (!stopped) setFraction(f);
        })
        .catch(() => undefined)
        .finally(() => {
          if (!stopped) timer = window.setTimeout(tick, PROGRESS_POLL_MS);
        });
    };
    tick();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [services, token]);
  if (fraction === null) return null;
  const percent = Math.round(fraction * 100);
  return (
    <progress
      max={100}
      value={percent}
      data-tt-role="progress"
      data-tt-id="busy.progress"
      data-tt-value={String(percent)}
      aria-label={`${String(percent)} percent`}
    />
  );
}

export function ActionsProvider({
  services,
  children,
  onQuit,
}: {
  services: ShellServices;
  children: ReactNode;
  onQuit?: () => void;
}) {
  const messages = useMessages();
  const dialogs = useDialogs();
  const [busy, setBusy] = useState<Busy | null>(null);
  // The router reads the application state from the mirror store when an action runs.
  const api = useMemo<ActionsApi>(
    () =>
      makeActions(
        services,
        messages,
        dialogs,
        () => services.store.getState().slices.appState as AppState | undefined,
        setBusy,
        onQuit,
      ),
    [services, messages, dialogs, onQuit],
  );

  return (
    <ActionsContext.Provider value={api}>
      {children}
      {busy && (
        <div
          className="busy-overlay"
          role="status"
          data-tt-role="dialog"
          data-tt-id="busy"
          data-tt-label={busy.title}
        >
          <span>{busy.title}…</span>
          {busy.token && <BusyProgress services={services} token={busy.token} />}
          {busy.token && (
            <button
              type="button"
              data-tt-role="button"
              data-tt-id="busy.cancel"
              onClick={() => {
                if (busy.token) void services.engine.cancel(busy.token);
              }}
            >
              Cancel
            </button>
          )}
        </div>
      )}
    </ActionsContext.Provider>
  );
}
