// What the window checks wait with (diagnostics builds only).

const BOUND_MS = 20_000;
export const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
export const el = (id: string) => document.querySelector<HTMLElement>(`[data-tt-id="${id}"]`);

export async function until<T>(
  what: string,
  f: () => T | null | undefined | false | Promise<T | null | undefined | false>,
) {
  const end = performance.now() + BOUND_MS;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (performance.now() > end) throw new Error(`waited for ${what}`);
    await pause(50);
  }
}
