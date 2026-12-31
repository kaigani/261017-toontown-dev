// Narrow reads of the mirror store (M5 C5.2b round 2, ruling E-84 item 3): a component reads the values it shows through
// `useStoreValue` with one of these, so a store change that does not change them (a playback frame changes the app
// state at every frame) renders nothing of it. Each returns a primitive or a reference the store keeps.
import type { StoreState } from './store';
import type { AppState } from './types';

const appStateOf = (s: StoreState) => s.slices.appState as AppState | null | undefined;

/** A project is open. */
export const projectOpen = (s: StoreState): boolean => Boolean(appStateOf(s)?.project);
/** The current scene's name. */
export const sceneName = (s: StoreState): string | null => appStateOf(s)?.scene?.name ?? null;
/** The current scene's id. */
export const sceneId = (s: StoreState): string | null => appStateOf(s)?.scene?.id ?? null;
/** The kernel's focused panel (the Focus button, `window.panel.set {focus}`), or null. */
export const focusedPanel = (s: StoreState): string | null => appStateOf(s)?.focusedPanel ?? null;
/** The working mode (`drawing`, `staging`), or null without a project. */
export const appMode = (s: StoreState): 'drawing' | 'staging' | null => appStateOf(s)?.mode ?? null;
/** The current element's id. */
export const currentElementId = (s: StoreState): string | null => appStateOf(s)?.element?.id ?? null;
/** The current element's type (`drawing`, `blur`, …). */
export const currentElementType = (s: StoreState): string | null => appStateOf(s)?.element?.type ?? null;
/** The current frame (frame-showing components only). */
export const currentFrame = (s: StoreState): number | null => appStateOf(s)?.frame ?? null;
/** The main window is full screen. */
export const fullScreenOn = (s: StoreState): boolean => appStateOf(s)?.fullScreen === true;
/** The start screen is shown. */
export const startScreenShown = (s: StoreState): boolean => appStateOf(s)?.startScreenVisible === true;

/** The main window's title (01 §5.1): project, modified, read-only, scene and frame. It shows the frame, so the one
 *  component that sets it renders at every playback frame (and nothing else of the window does). */
export const windowTitle = (s: StoreState): string => {
  const a = appStateOf(s);
  const p = a?.project;
  if (!a || !p) return 'Toontown';
  const parts = [`${p.name}${p.dirty ? ' *' : ''}${p.readOnly ? ' [read-only]' : ''}`];
  if (a.scene) parts.push(a.scene.name);
  if (a.frame !== null) parts.push(`frame ${String(a.frame)}`);
  return `${parts.join(' — ')} — Toontown`;
};

/** An `app.state.changed` notice that changes only the frame and the playback state (each playback frame): a panel
 *  that does not show the frame has nothing to read again for it; the frame itself reaches the panels that show it
 *  through `timeline.currentFrame.changed` (ten a second during playback) or `shell.playbackFrame`. */
export function frameOnlyNotice(name: string, payload: unknown): boolean {
  if (name !== 'app.state.changed') return false;
  const changed = (payload as { changed?: unknown } | null | undefined)?.changed;
  return (
    Array.isArray(changed) && changed.length > 0 && changed.every((c) => c === 'frame' || c === 'playback')
  );
}
