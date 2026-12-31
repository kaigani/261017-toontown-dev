// The desktop shell (M4 C4.1; ADR-0021). The window renders executor state and sends every user action back as a
// command: the mirror store follows the engine's numbered events; menus, shortcuts, toolbars, docking gestures and
// dialogs go through the action router; facts only the shell knows (modal state, text focus, view sizes, the rendered
// UI tree with the last event it reflects) are reported to the executor.
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { maybeRunIpcBench } from './diagnostics/ipcBench';
import { maybeRunTimingCheck } from './diagnostics/timingCheck';
import { DockArea } from './dock/DockArea';
import { useHost, type Envelope, type SpikeMode } from './ipc';
import { useEngineStatusMirror } from './shell/engineStatus';
import { isMac } from './keys/sequence';
import { LoadReportWindow } from './shell/LoadReportWindow';
import { ConfirmationSheet } from './shell/ConfirmationSheet';
import { panelTitle } from './panels/catalogue';
import { PanelBody } from './panels/PanelBody';
import { ColourEditor } from './colour/ColourEditor';
import { TintDialog } from './colour/TintDialog';
import type { TintTarget } from './colour/tintModel';
import { PreferencesDialog } from './prefs/PreferencesDialog';
import { ActionsProvider } from './shell/actions';
import { useActions } from './shell/actionsApi';
import { Dialog, DialogHost } from './shell/dialogs';
import { useDialogs } from './shell/dialogsApi';
import { MessageHost } from './shell/messages';
import { useMessages } from './shell/messagesApi';
import { StatusBar } from './shell/StatusBar';
import { fontsNoticeLine } from './shell/refusals';
import { MainToolbar, ToolPaletteRail } from './shell/Toolbars';
import {
  useAgentContextMenu,
  useEngineMirror,
  useNoBrowserMenus,
  usePageReady,
  useShortcuts,
  useTextFocusReport,
  useTreeReporter,
} from './shell/windowHooks';
import { toolbarRefs } from './shell/toolbarItems';
import type { UiNode } from './shell/uiTree';
import { StartScreen } from './start/StartScreen';
import { useShell, useSlice, useStoreValue, type ShellServices } from './state/context';
import { useRenderProbe } from './state/renderProbe';
import { focusedPanel, fullScreenOn, sceneName, startScreenShown, windowTitle } from './state/selectors';
import { ShellProvider } from './state/react';
import { createStore } from './state/store';
import type { AppState, Binding, Layout, PrefEntry, Theme, Tip } from './state/types';
import { applyTheme, useAppliedTheme } from './theme/theme';
import { CadenceProbe } from './canvas/CadenceProbe';
import { setCanvasLaunch } from './canvas/launch';
import { recordingHeld } from './canvas/recordingHold';
import { useActedSurface, usePressedPanelReport } from './shell/actedSurface';
import { useHoverDescription } from './shell/hoverDescription';

// M0 spike pages (C0.2 tablet, C0.3 canvas), loaded only when the host was started with --spike. They exist only in
// the diagnostics build (src/m0Diagnostics.d.ts): the default bundle contains neither page nor its chunk (C0.4).
const TabletSpike = __TT_M0_DIAGNOSTICS__
  ? lazy(() => import('./spikes/tablet/TabletSpike').then((m) => ({ default: m.TabletSpike })))
  : null;
const CanvasSpike = __TT_M0_DIAGNOSTICS__
  ? lazy(() => import('./spikes/canvas/CanvasSpike').then((m) => ({ default: m.CanvasSpike })))
  : null;
// M7 C7.1b: `--layout-check` judges the colour surfaces' layout (diagnostics build only).
const LayoutCheck = __TT_M0_DIAGNOSTICS__ ? lazy(() => import('./diagnostics/LayoutCheck')) : null;

/** Start-up runs once per application, even when React mounts the shell twice (development). */
const startupDone = { value: false };

/** A window other than the main window and the floats: the colour editor (`?surface=colourEditor`; M7 design note 3
 *  §4.1). */
export type Surface = 'colourEditor';

export function App({ floatPanel, surface }: { floatPanel?: string; surface?: Surface } = {}) {
  const host = useHost();
  const [spike, setSpike] = useState<SpikeMode | null>(null);
  useEffect(() => {
    host.spike.mode().then(setSpike, () => {
      setSpike(null);
    });
  }, [host]);
  // M0 diagnostics (C0.4): `--ipc-bench` runs the IPC benchmark at start-up; the host writes the report and exits
  // (or exits with status 2 when no report arrives). Absent from the default build.
  useEffect(() => {
    if (!__TT_M0_DIAGNOSTICS__) return;
    maybeRunIpcBench(host).then(
      () => undefined,
      () => undefined,
    );
  }, [host]);
  // M5 C5.1b: `--timing-check` runs the Timeline's three-way check (diagnostics build only).
  useEffect(() => {
    if (!__TT_M0_DIAGNOSTICS__) return;
    maybeRunTimingCheck(host).then(
      () => undefined,
      () => undefined,
    );
  }, [host]);

  const services = useMemo<ShellServices>(() => {
    const store = createStore(host.engine);
    return {
      engine: host.engine,
      store,
      run: (command, params, options) => host.engine.run(command, params, options).done,
    };
  }, [host]);

  if (spike && TabletSpike && CanvasSpike) {
    return (
      <Suspense fallback={<p>Loading spike…</p>}>
        {spike.name === 'canvas' ? <CanvasSpike mode={spike} /> : <TabletSpike mode={spike} />}
      </Suspense>
    );
  }
  return (
    <ShellProvider services={services}>
      <Shell floatPanel={floatPanel} surface={surface} />
    </ShellProvider>
  );
}

function Shell({ floatPanel, surface }: { floatPanel?: string | undefined; surface?: Surface | undefined }) {
  const services = useShell();
  const tips = useSlice('tips') as readonly Tip[] | undefined;
  const suppressed = useMemo(
    () => new Set((tips ?? []).filter((t) => t.suppressed).map((t) => t.messageId)),
    [tips],
  );
  return (
    <MessageHost engine={services.engine} suppressed={suppressed}>
      <DialogHost>
        <ShellWithActions floatPanel={floatPanel} surface={surface} />
      </DialogHost>
    </MessageHost>
  );
}

function ShellWithActions({
  floatPanel,
  surface,
}: {
  floatPanel?: string | undefined;
  surface?: Surface | undefined;
}) {
  const services = useShell();
  return (
    <ActionsProvider services={services}>
      {surface === 'colourEditor' ? (
        <ColourEditorWindow />
      ) : floatPanel ? (
        <FloatWindow panelId={floatPanel} />
      ) : (
        <Window />
      )}
      {LayoutCheck && (
        <Suspense fallback={null}>
          <LayoutCheck editor={surface === 'colourEditor'} float={floatPanel} />
        </Suspense>
      )}
    </ActionsProvider>
  );
}

/**
 * A window beside the main one (a float, the colour editor): the shared mirror store, shortcuts, sensors, UI tree and
 * theme, under the window tree node `nodeId`, titled `title`.
 */
function useSubWindow(nodeId: string, title: string) {
  const host = useHost();
  const services = useShell();
  const actions = useActions();
  const prefsSlice = useSlice('prefs') as readonly PrefEntry[] | undefined;
  const themesSlice = useSlice('themes') as readonly Theme[] | undefined;
  const keymapSlice = useSlice('keymap') as readonly Binding[] | undefined;
  const prefs = prefsSlice ?? [];
  const themes = useMemo(() => themesSlice ?? [], [themesSlice]);
  const keymap = useMemo(() => keymapSlice ?? [], [keymapSlice]);
  useEngineMirror(services, false);
  useEngineStatusMirror(host);
  useShortcuts(services, actions, keymap, isMac());
  useTextFocusReport(services);
  useActedSurface(useStoreValue(focusedPanel));
  usePressedPanelReport(services);
  usePageReady(services);
  useNoBrowserMenus();
  const node = useCallback((): UiNode => ({ role: 'window', id: nodeId, label: title }), [nodeId, title]);
  useTreeReporter(services, node);
  const themeId = prefs.find((p) => p.key === 'interface.theme')?.value;
  useEffect(() => {
    applyTheme(typeof themeId === 'string' ? themeId : 'system', themes);
  }, [themeId, themes]);
  useEffect(() => {
    document.title = title;
  }, [title]);
}

/** The colour editor's own window (03 §6.3: floating and modeless; M7 design note 3 §4.1). The host opens and closes it
 *  as the kernel's editor state says; the body owns the pending value. */
function ColourEditorWindow() {
  useRenderProbe('ColourEditorWindow');
  useSubWindow('colour-editor', 'Colour Editor');
  return (
    <div className="float-window colour-editor-window" data-tt-role="group" data-tt-id="colourEditorWindow">
      <div className="float-body">
        <ColourEditor />
      </div>
    </div>
  );
}

/**
 * A floating panel's own window (01 §5.4; ruling O-2): the panel, a title strip (double-click docks it), the shared
 * mirror store, shortcuts, sensors and UI tree. Its OS gestures (move, resize, close, focus) are the host's to turn
 * into `window.panel.set`; nothing here owns state.
 */
function FloatWindow({ panelId }: { panelId: string }) {
  const actions = useActions();
  // Each slice read narrowly (ruling E-84 item 3): a playback frame renders nothing of the float's shell.
  useRenderProbe('FloatWindow');
  // The window's title: the panel's, with the current scene for the Exposure Sheet (04 line 805; E-82 item 6).
  const title = panelTitle(panelId, useStoreValue(sceneName));
  useSubWindow(`float-${panelId}`, title);
  return (
    <div className="float-window" data-tt-role="group" data-tt-id={`float.${panelId}`}>
      <div
        className="float-title"
        data-tt-role="text"
        data-tt-id={`float.${panelId}.title`}
        title="Double-click to dock"
        onDoubleClick={() => {
          void actions.run('window.panel.set', { panelId, floating: false });
        }}
      >
        {title}
      </div>
      <div className="float-body">
        <PanelBody panelId={panelId} />
      </div>
    </div>
  );
}

function Window() {
  const services = useShell();
  const host = useHost();
  // The toolbar button or tool under the pointer: its description on the status bar (01 line 876; C61C-R1-02).
  useHoverDescription(services.engine);
  // `--canvas-metrics`: the cadence control of ruling D-33 runs.
  const [measuring, setMeasuring] = useState(false);
  const actions = useActions();
  const dialogs = useDialogs();
  const messages = useMessages();
  // Each slice read narrowly (ruling E-84 item 3): the window renders for its layout, preferences, themes, keymap,
  // full-screen and start-screen state and its refresh errors, not at every playback frame (the window title, which
  // shows the frame, is `WindowTitle`'s).
  useRenderProbe('Window');
  const layout = useSlice('layout') as Layout | undefined;
  const prefsSlice = useSlice('prefs') as readonly PrefEntry[] | undefined;
  const themesSlice = useSlice('themes') as readonly Theme[] | undefined;
  const keymapSlice = useSlice('keymap') as readonly Binding[] | undefined;
  const prefs = prefsSlice ?? [];
  const themes = useMemo(() => themesSlice ?? [], [themesSlice]);
  const keymap = useMemo(() => keymapSlice ?? [], [keymapSlice]);
  const fullScreen = useStoreValue(fullScreenOn);
  const startScreen = useStoreValue(startScreenShown);
  const errors = useStoreValue((st) => st.errors);
  const root = useRef<HTMLDivElement | null>(null);
  const mac = isMac();

  useEngineMirror(services, true);
  useEngineStatusMirror(host);
  useAgentContextMenu(services);

  // Start-up (01 §1.1 rules 7-8): documents requested before the window existed take precedence over the start-up
  // behaviour preference. Runs once per application (React may mount twice in development).
  useEffect(() => {
    if (startupDone.value) return;
    startupDone.value = true;
    void (async () => {
      const { open, canvas } = await host.startup();
      if (canvas) {
        setCanvasLaunch(canvas);
        setMeasuring(canvas.metrics);
      }
      if (open.length > 0) {
        for (const path of open) await actions.perform('project.open', { path });
        return;
      }
      const env = await services.engine.run('prefs.get', { keys: ['general.startup.behaviour'] }).done;
      const values = (env.result as { values?: Record<string, unknown> } | undefined)?.values ?? {};
      switch (values['general.startup.behaviour']) {
        case 'lastProject': {
          const recent = await services.engine.run('project.recent.list', {}).done;
          const first = Array.isArray(recent.result)
            ? (recent.result[0] as { path?: unknown } | undefined)
            : undefined;
          if (typeof first?.path === 'string') await actions.perform('project.open', { path: first.path });
          break;
        }
        case 'openDialog':
          await actions.perform('project.open');
          break;
        case 'newDialog':
          await actions.perform('project.create');
          break;
        case 'newDefaultProject':
          await actions.perform('project.create', { name: 'Untitled' });
          break;
        default:
          break;
      }
    })();
  }, [actions, host, services]);

  // Host notices: open the preferences window or the help viewer when a command asks for them.
  const openPreferences = useCallback(
    async (category?: string) => {
      const s = services.store.getState().slices;
      await dialogs.open<boolean>('Preferences', (close) => (
        <PreferencesDialog
          services={services}
          prefs={(s.prefs as readonly PrefEntry[] | undefined) ?? []}
          keymap={(s.keymap as readonly Binding[] | undefined) ?? []}
          tips={(s.tips as readonly Tip[] | undefined) ?? []}
          themes={(s.themes as readonly Theme[] | undefined) ?? []}
          {...(category ? { initialCategory: category } : {})}
          close={close}
        />
      ));
    },
    [dialogs, services],
  );
  const openHelp = useCallback(
    async (topic?: string) => {
      const env = await services.engine.run(
        'ui.help.get',
        topic?.includes('.') ? { commandId: topic } : { panelId: 'history' },
      ).done;
      const r = (env.result ?? { title: 'Documentation', text: '' }) as { title: string; text: string };
      await dialogs.open<null>('Help', (close) => (
        <Dialog
          id="help"
          title={r.title}
          onCancel={() => {
            close(null);
          }}
        >
          <pre className="help-text" data-tt-role="text" data-tt-id="help.text">
            {r.text}
          </pre>
        </Dialog>
      ));
    },
    [dialogs, services],
  );
  // The tint dialogs (M7 design note 3 §5), opened and closed by the kernel's `shell.tintDialog` notice: one at a time.
  const tintClose = useRef<(() => void) | null>(null);
  const openTint = useCallback(
    async (target: TintTarget) => {
      tintClose.current?.();
      const render = (close: (v: null) => void) => {
        tintClose.current = () => {
          close(null);
        };
        return (
          <TintDialog
            target={target}
            submit={(command, params) => actions.submitTyped(command, params)}
            close={() => {
              close(null);
            }}
          />
        );
      };
      await (target.mode === 'offset'
        ? dialogs.open<null>('Tint Offset', render)
        : dialogs.open<null>('Tint Blend', render));
      tintClose.current = null;
    },
    [actions, dialogs],
  );
  useEffect(
    () =>
      services.store.onEvent((e) => {
        const p = (e.payload ?? {}) as Record<string, unknown>;
        if (e.name === 'shell.tintDialog') {
          if (
            p['open'] === true &&
            (p['mode'] === 'offset' || p['mode'] === 'blend') &&
            typeof p['paletteId'] === 'string' &&
            typeof p['styleId'] === 'string'
          )
            void openTint({ mode: p['mode'], paletteId: p['paletteId'], styleId: p['styleId'] });
          else if (p['open'] === false) tintClose.current?.();
        }
        if (e.name === 'shell.preferences')
          void openPreferences(typeof p['category'] === 'string' ? p['category'] : undefined);
        if (e.name === 'shell.help') void openHelp(typeof p['topic'] === 'string' ? p['topic'] : undefined);
        // A call waits for the system font list (ruling E-43): the status line says so (the one notice path, D-87).
        if (e.name === 'shell.fontsLoading') {
          const line = fontsNoticeLine(e.payload);
          if (line !== null) messages.status(line, 'info');
        }
        // The kernel tells a person once per session that playback is silent (07 line 126): on the status line, which
        // is not reported back (a notification would be, and would come back as this event).
        if (
          e.name === 'ui.message.shown' &&
          p['source'] === 'user' &&
          p['messageId'] === 'sound.deviceUnavailable' &&
          typeof p['text'] === 'string'
        )
          messages.status(p['text'], 'warning');
        if (e.name === 'ui.message.shown' && p['source'] === 'agent') {
          // Agent-originated messages are non-modal (01 §12.1 rule 6).
          messages.notify({
            severity: p['severity'] === 'warning' || p['severity'] === 'error' ? p['severity'] : 'info',
            messageId: typeof p['messageId'] === 'string' ? p['messageId'] : 'agent',
            text: typeof p['text'] === 'string' ? p['text'] : '',
          });
        }
      }),
    [messages, openHelp, openPreferences, openTint, services],
  );

  // Notices of the host (for example the agent server could not start): shown, non-modal.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void host
      .onHostNotice((n) => {
        messages.notify({ severity: n.severity, messageId: n.messageId, text: n.text });
      })
      .then((u) => {
        if (disposed) u();
        else unlisten = u;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [host, messages]);

  // A native menu item's hint (Open Recent's full path, 01 §3.3 line 190): shown on the status bar's left line while
  // the item is highlighted (StatusBar's `tt-menu-hint`).
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void host
      .onMenuHint((text) => {
        window.dispatchEvent(new CustomEvent<string | null>('tt-menu-hint', { detail: text }));
      })
      .then((u) => {
        if (disposed) u();
        else unlisten = u;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [host]);

  // A highlighted native menu item's description (01 §9.1; C6.1c item 3): the status bar's description segment shows it
  // while it is set (StatusBar's `tt-menu-description`).
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void host
      .onMenuDescription?.((text) => {
        window.dispatchEvent(new CustomEvent<string | null>('tt-menu-description', { detail: text }));
      })
      .then((u) => {
        if (disposed) u();
        else unlisten = u;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [host]);

  // Menu items forwarded by the host: one action each.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void host
      .onMenuCommand((event) => {
        // Ruling F-105 item 3 (05 line 1056): a native menu accelerator fired while a recording's press is held runs
        // nothing, as the key bindings do not (the menu cannot be opened with the button held; only an accelerator
        // can reach here then).
        if (recordingHeld()) return;
        void actions.perform(event.command, event.params);
      })
      .then((u) => {
        if (disposed) u();
        else unlisten = u;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [actions, host]);

  // The theme follows `interface.theme` (01 §5.8).
  const themeId = prefs.find((p) => p.key === 'interface.theme')?.value;
  useEffect(() => {
    applyTheme(typeof themeId === 'string' ? themeId : 'system', themes);
  }, [themeId, themes]);

  useShortcuts(services, actions, keymap, mac);
  useTextFocusReport(services);
  useActedSurface(useStoreValue(focusedPanel));
  usePressedPanelReport(services);
  usePageReady(services);
  useNoBrowserMenus();
  const mainNode = useCallback((): UiNode => {
    const app = services.store.getState().slices.appState as AppState | undefined;
    return {
      role: 'window',
      id: 'main',
      label: app?.project ? `Toontown — ${app.project.name}` : 'Toontown',
    };
  }, [services]);
  useTreeReporter(services, mainNode);

  // The toolbar's command references: their availability is read from the kernel with every refresh (ruling O-10).
  const items = (fullScreen ? layout?.fullScreen : layout)?.mainToolbar.items;
  const itemsKey = (items ?? []).join('|');
  useEffect(() => {
    services.store.watch(toolbarRefs(itemsKey ? itemsKey.split('|') : []));
  }, [itemsKey, services]);
  // The applied theme is part of the reported tree (the app group's value), so an agent sees what the user sees.
  const appliedTheme = useAppliedTheme();
  return (
    <div className="app" ref={root} data-tt-role="group" data-tt-id="app" data-tt-value={appliedTheme}>
      <MainToolbar layout={layout} fullScreen={fullScreen} />
      <div className="workspace-row">
        <ToolPaletteRail layout={layout} fullScreen={fullScreen} />
        <main className="dock-main">
          <DockArea layout={layout} fullScreen={fullScreen} />
        </main>
      </div>
      <StatusBar />
      <WindowTitle />
      {startScreen && <StartScreen />}
      {/* Stacked, so the reads that failed never hide the banner's Restart (they fail too while the engine is stopped). */}
      <div className="top-notices">
        <EngineBanner />
        <RefreshErrors errors={errors} />
      </div>
      <LoadReportWindow />
      <ConfirmationSheet />
      <CadenceProbe enabled={measuring} />
    </div>
  );
}

/** The main window's title (01 §5.1): project, modified, read-only, scene and frame. It shows the frame, so it renders
 *  at every playback frame; it renders nothing (ruling E-84 item 3: the rest of the window does not render for a frame). */
function WindowTitle() {
  useRenderProbe('WindowTitle');
  const title = useStoreValue(windowTitle);
  useEffect(() => {
    document.title = title;
  }, [title]);
  return null;
}

/** The engine stopped answering (reviews/M4-design-engine-restart.md): Wait or Restart, the user's choice. */
/** "12:34:56" in local time, from an ISO timestamp. */
function clockTime(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleTimeString();
}

function EngineBanner() {
  const host = useHost();
  const { store, engine } = useShell();
  const messages = useMessages();
  const [stuck, setStuck] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  // The last autosave the window saw (the confirmation names it: work after it is lost; ruling O-14).
  const [autosaved, setAutosaved] = useState<string | null>(null);
  useEffect(
    () =>
      store.onEvent((e) => {
        const p = (e.payload ?? {}) as Record<string, unknown>;
        if (e.name === 'project.autosaved' && typeof p['savedAt'] === 'string') setAutosaved(p['savedAt']);
        if (e.name === 'project.closed' || e.name === 'project.opened') setAutosaved(null);
      }),
    [store],
  );
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    void host
      .onEngineStatus((s) => {
        setStuck(s.notResponding);
        if (!s.notResponding) setDismissed(false);
      })
      .then((u) => {
        if (disposed) u();
        else unlisten = u;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [host]);
  if (!stuck || dismissed) return null;
  return (
    <div className="engine-banner" role="alert" data-tt-role="dialog" data-tt-id="engineNotResponding">
      <strong>The engine is not responding.</strong> A command may still be running. Work since the last
      autosave{autosaved ? ` (${clockTime(autosaved)})` : ''} is only in the engine; restarting offers the
      autosave as recoverable work.
      <button
        type="button"
        data-tt-role="button"
        data-tt-id="engine.wait"
        onClick={() => {
          setDismissed(true);
        }}
      >
        Wait
      </button>
      <button
        type="button"
        data-tt-role="button"
        data-tt-id="engine.restart"
        onClick={() => {
          void (async () => {
            const since = autosaved
              ? `Work after the last autosave (${clockTime(autosaved)}) will be lost; the autosave is offered as recoverable work.`
              : 'No autosave was made in this session: unsaved work will be lost.';
            const answer = await messages.show({
              severity: 'warning',
              messageId: 'engine.restartConfirm',
              title: 'Restart the engine?',
              text: `The engine is not responding. ${since}`,
              buttons: [
                // D-49 item 2: a destructive question defaults to Cancel (unsaved work since the autosave is lost).
                { id: 'restart', label: 'Restart', role: 'destructive' },
                { id: 'cancel', label: 'Cancel', role: 'cancel' },
              ],
            });
            if (answer.button !== 'restart') return;
            const { generation } = await host.restartEngine();
            engine.setGeneration(generation);
            setStuck(false);
            await store.resync();
          })();
        }}
      >
        Restart the engine
      </button>
    </div>
  );
}

/** A slice that cannot be read is shown, not hidden. */
function RefreshErrors({ errors }: { errors: Partial<Record<string, string>> }) {
  const entries = Object.entries(errors);
  if (entries.length === 0) return null;
  return (
    <div className="refresh-errors" role="alert" data-tt-role="text" data-tt-id="refreshErrors">
      {entries.map(([k, v]) => (
        <div key={k}>
          {k}: {v}
        </div>
      ))}
    </div>
  );
}

export type { Envelope };
