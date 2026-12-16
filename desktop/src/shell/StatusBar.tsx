// The status bar (01 §9.1; M4 C4.1): description, context, pointer and selection, playback, and the agent indicator
// (01 §12.1 rule 9, 11 §6.4) with Pause, Stop and Activity. The segment texts come from `ui.statusBar.get`, so the
// GUI and an agent read the same thing; the left end shows the last status line.
import {
  memo,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type HTMLAttributes,
  type ReactNode,
  type RefObject,
} from 'react';
import { createPortal } from 'react-dom';

import { COMMAND_INDEX } from '../ipc/generated/commands';
import { commandLabel } from './commandLabel';
import { useShell, useSlice, useStoreValue } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';
import type { AgentServerStatus, StatusBarTexts } from '../state/types';
import { useActions } from './actionsApi';
import type { StatusLine } from './messagesApi';

export function StatusBar() {
  useRenderProbe('StatusBar');
  const texts = useSlice('statusBar') as StatusBarTexts | undefined;
  const { store } = useShell();
  const [line, setLine] = useState<StatusLine | null>(null);
  // A highlighted native menu item's hint (Open Recent's full path, 01 §3.3 line 190): shown instead of the status
  // line while it is set; the status line is back when it clears.
  const [hint, setHint] = useState<string | null>(null);
  // A highlighted native menu item's or hovered control's description (01 §9.1, line 876; C6.1c item 3), shown in the
  // description segment while set. When it clears, the segment is empty at once and then shows the kernel's text read
  // again (`ui.statusBar.get`): the drawn segment and the agent's read are one state (C61C-R2-03: the slice still held
  // the text read while the control was hovered). `''` is that empty-until-read state.
  const [menuDescription, setMenuDescription] = useState<string | null>(null);
  useEffect(() => {
    const onDescription = (e: Event) => {
      const t = (e as CustomEvent<string | null>).detail;
      if (typeof t === 'string' && t !== '') {
        setMenuDescription(t);
        return;
      }
      setMenuDescription('');
      void store
        .refresh(['statusBar'])
        .catch(() => undefined)
        .then(() => {
          setMenuDescription((now) => (now === '' ? null : now));
        });
    };
    window.addEventListener('tt-menu-description', onDescription);
    return () => {
      window.removeEventListener('tt-menu-description', onDescription);
    };
  }, [store]);
  useEffect(() => {
    const on = (e: Event) => {
      setLine((e as CustomEvent<StatusLine | null>).detail);
    };
    const onHint = (e: Event) => {
      const t = (e as CustomEvent<string | null>).detail;
      setHint(typeof t === 'string' && t !== '' ? t : null);
    };
    window.addEventListener('tt-status-line', on);
    window.addEventListener('tt-menu-hint', onHint);
    return () => {
      window.removeEventListener('tt-status-line', on);
      window.removeEventListener('tt-menu-hint', onHint);
    };
  }, []);
  if (texts && !texts.visible) return null;
  return (
    <footer className="status-bar" role="status" data-tt-role="statusBar" data-tt-id="statusBar">
      <span
        className={`status-message status-${hint !== null ? 'info' : (line?.kind ?? 'info')}`}
        data-tt-role="text"
        data-tt-id="status.line"
      >
        {hint ?? line?.text ?? ''}
      </span>
      <span className="status-description" data-tt-role="text" data-tt-id="status.description">
        {menuDescription ?? texts?.description ?? ''}
      </span>
      <span className="status-context" data-tt-role="text" data-tt-id="status.context">
        {texts?.context ?? ''}
      </span>
      <span className="status-pointer" data-tt-role="text" data-tt-id="status.pointer">
        {texts?.pointer ?? ''}
      </span>
      <span className="status-playback" data-tt-role="text" data-tt-id="status.playback">
        {texts?.playback ?? ''}
      </span>
      <AgentIndicator />
      {/* The jobs segment is the bar's last, its width reserved while no job runs (ruling F-132 item 2): nothing to its
          right grows (the agent indicator's text does), so a job's start never moves it under a person's pointer. */}
      <JobsIndicator />
    </footer>
  );
}

/** A job as `job.list` answers it (11 §15.2). */
interface JobRow {
  jobId: string;
  commandId: string;
  state: string;
  progress: number;
  message: string;
  session: string;
  cancellable?: boolean;
}

const isRunning = (j: JobRow) => j.state === 'running' || j.state === 'queued';

/** Places a status-bar popup: its right edge at its segment's, its bottom just above the bar (client pixels). */
function placePopup(popup: HTMLElement | null, anchor: HTMLElement | null) {
  if (!popup || !anchor) return;
  const r = anchor.getBoundingClientRect();
  const top = anchor.closest('.status-bar')?.getBoundingClientRect().top ?? r.top;
  popup.style.right = `${String(Math.max(0, Math.round(window.innerWidth - r.right)))}px`;
  popup.style.bottom = `${String(Math.max(0, Math.round(window.innerHeight - top + 2)))}px`;
}

/** A status-bar popup, the progress window or the agent sessions (ruling F-132 item 1, C63B-R1B-02; 01 lines 925-927):
 *  rendered at the top of the page (a portal into the document's body) and fixed above its segment, so the bar, which
 *  clips its own overflow, never clips it, and a click on its Cancel reaches the Cancel rather than the view beneath.
 *  Placed in the layout pass before the first paint, after each render, and when the window is resized. */
function StatusPopup(
  props: {
    anchor: RefObject<HTMLElement | null>;
    className: string;
    children: ReactNode;
  } & Omit<HTMLAttributes<HTMLSpanElement>, 'className' | 'children' | 'style'>,
) {
  const { anchor, className, children, ...rest } = props;
  const popup = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    placePopup(popup.current, anchor.current);
  });
  useEffect(() => {
    const place = () => {
      placePopup(popup.current, anchor.current);
    };
    window.addEventListener('resize', place);
    return () => {
      window.removeEventListener('resize', place);
    };
  }, [anchor]);
  return createPortal(
    <span {...rest} ref={popup} className={className}>
      {children}
    </span>,
    document.body,
  );
}

const JobsIndicator = memo(function JobsIndicator() {
  useRenderProbe('JobsIndicator');
  const { engine } = useShell();
  const actions = useActions();
  const agents = useSlice('agents') as AgentServerStatus | undefined;
  const [jobs, setJobs] = useState<readonly JobRow[]>([]);
  const [open, setOpen] = useState(false);
  // The jobs whose Cancel the person pressed (ruling F-134 item 1): the row says so at once and its Cancel is disabled
  // until the job ends or the cancel is refused. A job may see the request late (a skin's preparation is not divided,
  // design note 12 §12), and a click must never meet seconds of nothing.
  const [cancelling, setCancelling] = useState<ReadonlySet<string>>(() => new Set());
  const seen = useRef(new Set<string>());
  const area = useRef<HTMLSpanElement>(null);
  const reread = useRef<() => void>(() => undefined);
  const running = jobs.filter(isRunning);
  const forget = (id: string) => {
    setCancelling((c) => {
      const next = new Set(c);
      next.delete(id);
      return next;
    });
  };
  useEffect(() => {
    let stopped = false;
    let off: (() => void) | null = null;
    const read = () => {
      void engine
        .run('job.list', { all: true })
        .done.then((env) => {
          const answer: unknown = env.status === 'ok' ? env.result : null;
          const list = (Array.isArray(answer) ? answer : []) as JobRow[];
          if (stopped) return;
          setJobs(list);
          setCancelling((c) => {
            const live = [...c].filter((id) => list.some((j) => j.jobId === id && isRunning(j)));
            return live.length === c.size ? c : new Set(live);
          });
          // A running job of another session not seen before opens the window (01 §9.5: long operations show it).
          const fresh = list.filter((j) => isRunning(j) && !seen.current.has(j.jobId));
          for (const j of fresh) seen.current.add(j.jobId);
          if (fresh.some((j) => j.session.startsWith('agent:'))) setOpen(true);
          if (!list.some(isRunning)) setOpen(false);
        })
        .catch(() => undefined);
    };
    reread.current = read;
    read();
    void engine
      .onEvent((e) => {
        if (e.name === 'job.progress' || e.name === 'job.finished') read();
      })
      .then((u) => {
        if (stopped) u();
        else off = u;
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);
  const count = running.length;
  const who = (session: string) => {
    if (!session.startsWith('agent:')) return 'You';
    const id = session.slice('agent:'.length);
    const s = agents?.sessions.find((x) => x.sessionId === id);
    return `Agent: ${s?.client ?? id}`;
  };
  return (
    <span className="status-jobs-area" ref={area}>
      <button
        type="button"
        className="status-jobs"
        disabled={count === 0}
        aria-expanded={open && count > 0}
        aria-hidden={count > 0 ? undefined : true}
        data-tt-role="button"
        data-tt-id="status.jobs"
        data-tt-gui-only="disclose"
        onClick={() => {
          setOpen((o) => !o);
        }}
      >
        {count > 0 ? `${String(count)} job${count === 1 ? '' : 's'} running` : ''}
      </button>
      {open && count > 0 && (
        <StatusPopup
          anchor={area}
          className="jobs-window"
          role="dialog"
          aria-modal="false"
          aria-label="Jobs"
          data-tt-role="dialog"
          data-tt-id="jobsWindow"
          data-tt-surface="jobsWindow"
          onKeyDown={(e) => {
            if (e.key === 'Escape') setOpen(false);
          }}
        >
          <strong>Jobs</strong>
          {running.map((j) => {
            const title = (COMMAND_INDEX as Record<string, { label?: string } | undefined>)[j.commandId]
              ?.label;
            const percent = Math.round(Math.min(Math.max(j.progress, 0), 1) * 100);
            const stopping = cancelling.has(j.jobId);
            return (
              <span
                key={j.jobId}
                className="jobs-row"
                data-tt-role="group"
                data-tt-id={`jobsWindow.job.${j.jobId}`}
              >
                <span className="jobs-title" data-tt-role="text" data-tt-id={`jobsWindow.title.${j.jobId}`}>
                  {title ?? j.commandId} ({who(j.session)})
                </span>
                <span className="jobs-step" data-tt-role="text" data-tt-id={`jobsWindow.step.${j.jobId}`}>
                  {stopping ? 'Cancelling…' : j.message || (j.state === 'queued' ? 'Waiting' : '')}
                </span>
                <progress
                  max={100}
                  value={percent}
                  aria-label={`${title ?? j.commandId} progress`}
                  data-tt-role="progress"
                  data-tt-id={`jobsWindow.progress.${j.jobId}`}
                  data-tt-value={String(percent)}
                />
                {(j.cancellable !== false || stopping) && (
                  <button
                    type="button"
                    disabled={stopping}
                    data-tt-role="button"
                    data-tt-id={`jobsWindow.cancel.${j.jobId}`}
                    data-tt-command="job.cancel"
                    data-tt-params={JSON.stringify({ jobId: j.jobId })}
                    onClick={() => {
                      const id = j.jobId;
                      setCancelling((c) => new Set(c).add(id));
                      void actions.run('job.cancel', { jobId: id }).then(
                        (env) => {
                          if (env.status !== 'ok') forget(id);
                          reread.current();
                        },
                        () => {
                          forget(id);
                        },
                      );
                    }}
                  >
                    Cancel
                  </button>
                )}
              </span>
            );
          })}
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="jobsWindow.close"
            data-tt-gui-only="dismiss"
            onClick={() => {
              setOpen(false);
            }}
          >
            Close
          </button>
        </StatusPopup>
      )}
    </span>
  );
});

/** Persistent while an agent is connected; a distinct acting state; Pause/Resume, Stop, Activity (11 §6.4). */
export const AgentIndicator = memo(function AgentIndicator() {
  useRenderProbe('AgentIndicator');
  const status = useSlice('agents') as AgentServerStatus | undefined;
  const acting = useStoreValue((st) => st.acting);
  const actions = useActions();
  const { engine } = useShell();
  const [open, setOpen] = useState(false);
  const indicator = useRef<HTMLSpanElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const [activity, setActivity] = useState<readonly Record<string, unknown>[]>([]);
  const sessions = status?.sessions ?? [];
  if (sessions.length === 0) {
    return (
      <span
        className="agent-indicator idle"
        data-tt-role="agentIndicator"
        data-tt-id="agent"
        data-tt-value="none"
      >
        {status?.enabled ? 'Agent server on' : ''}
      </span>
    );
  }
  const busy = acting.length > 0;
  const names = sessions.map((s) => s.client).join(', ');
  return (
    <span
      ref={indicator}
      className={busy ? 'agent-indicator acting' : 'agent-indicator connected'}
      data-tt-role="agentIndicator"
      data-tt-id="agent"
      data-tt-value={busy ? 'acting' : 'connected'}
      data-tt-label={names}
      onKeyDown={(e) => {
        // From the toggle and from inside the popover (a portal's events come here too). Elsewhere Escape keeps its own
        // meaning: the popover can stay open beside a gesture, which Escape cancels.
        if (!open || e.key !== 'Escape') return;
        e.preventDefault();
        e.stopPropagation();
        setOpen(false);
        toggle.current?.focus();
      }}
    >
      <button
        ref={toggle}
        type="button"
        aria-expanded={open}
        data-tt-role="button"
        data-tt-id="agent.toggle"
        data-tt-gui-only="disclose"
        onClick={() => {
          setOpen(!open);
          // Not every web view focuses a clicked button, and Escape is heard from here.
          toggle.current?.focus();
          if (!open) {
            void engine.run('agent.activity.list', { limit: 20 }).done.then((env) => {
              setActivity(Array.isArray(env.result) ? (env.result as Record<string, unknown>[]) : []);
            });
          }
        }}
      >
        {busy
          ? `Agent acting: ${acting.map((a) => `${a.client} (${commandLabel(a.commandId, a)})`).join(', ')}`
          : `Agent: ${names}`}
      </button>
      {open && (
        <StatusPopup
          anchor={indicator}
          className="agent-popover"
          role="dialog"
          aria-label="Agent sessions"
          data-tt-role="popover"
          data-tt-id="agent.popover"
        >
          {sessions.map((s) => (
            <span
              key={s.sessionId}
              className="agent-session"
              data-tt-role="group"
              data-tt-id={`agent.${s.sessionId}`}
            >
              <strong>{s.client}</strong> ({s.policy})
              <button
                type="button"
                data-tt-role="button"
                data-tt-id={`agent.${s.sessionId}.pause`}
                data-tt-command="agent.session.pause"
                onClick={() => {
                  void actions.run('agent.session.pause', { sessionId: s.sessionId });
                }}
              >
                Pause
              </button>
              <button
                type="button"
                data-tt-role="button"
                data-tt-id={`agent.${s.sessionId}.resume`}
                data-tt-command="agent.session.resume"
                onClick={() => {
                  void actions.run('agent.session.resume', { sessionId: s.sessionId });
                }}
              >
                Resume
              </button>
              <button
                type="button"
                data-tt-role="button"
                data-tt-id={`agent.${s.sessionId}.stop`}
                data-tt-command="agent.session.disconnect"
                onClick={() => {
                  void actions.run('agent.session.disconnect', { sessionId: s.sessionId });
                }}
              >
                Stop
              </button>
            </span>
          ))}
          <span className="agent-activity" data-tt-role="list" data-tt-id="agent.activity">
            <strong>Activity</strong>
            <button
              type="button"
              data-tt-role="button"
              data-tt-id="agent.openActivity"
              data-tt-command="window.panel.set"
              data-tt-params={JSON.stringify({ panelId: 'activity', visible: true, focus: true })}
              onClick={() => {
                setOpen(false);
                void actions.run('window.panel.set', { panelId: 'activity', visible: true, focus: true });
              }}
            >
              Activity…
            </button>
            {activity.map((a) => {
              const did = typeof a['commandId'] === 'string' ? commandLabel(a['commandId'], a['params']) : '';
              const line = `${did} — ${typeof a['status'] === 'string' ? a['status'] : ''}`;
              return (
                <span key={String(a['seq'])} className="activity-entry" data-tt-role="text" title={line}>
                  {line}
                </span>
              );
            })}
          </span>
        </StatusPopup>
      )}
    </span>
  );
});
