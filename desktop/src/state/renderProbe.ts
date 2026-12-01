// A render counter for tests (M5 C5.2b round 2, ruling E-84 item 3): a component names itself with `useRenderProbe`,
// and a test that installs a probe learns which components rendered during a stretch of events (thirty playback
// frames: only the frame-showing ones may). Without a probe installed (the application) it does nothing.
type Probe = (name: string) => void;

let probe: Probe | null = null;

/** Installs (or removes, with null) the probe a test counts renders with. */
export function setRenderProbe(p: Probe | null): void {
  probe = p;
}

/** Called once in the body of a component the probe counts. */
export function useRenderProbe(name: string): void {
  probe?.(name);
}
