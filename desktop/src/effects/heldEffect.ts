// A slider's value before its release (M7 C7.2b, design note reviews/M7-design-effects-window.md §2, §5.1): sent to the
// kernel as `fx_preview`, one at a time and the newest only, and dropped without a trace when the drag is. The Camera
// view's scene answers show it, so the view is told to ask again each time the kernel has taken or dropped one. Pure but
// for the host's one call and that notice.

import type { FxPreview } from '../ipc/engine';

/** The window's notice that the kernel's held value is another one: a Camera view asks for its scene again. */
export const EFFECT_HELD_EVENT = 'tt-effect-held';

export class HeldEffect {
  private flying: Promise<void> | null = null;
  private next: { value: FxPreview | null } | null = null;
  private holds = false;

  constructor(
    private readonly send: (value: FxPreview | null) => Promise<void>,
    /** The kernel refused a held value: the release would be refused so. */
    private readonly refused: (e: unknown) => void = () => undefined,
  ) {}

  /** Holds `value`: at once, or when the one on its way has arrived, with what was held last by then. */
  hold(value: FxPreview): void {
    this.holds = true;
    this.next = { value };
    this.pump();
  }

  /** Nothing is held from now on (Escape, the surface going). */
  drop(): void {
    if (!this.holds) return;
    this.holds = false;
    this.next = { value: null };
    this.pump();
  }

  /** Before the release's command: nothing more is sent, and the one on its way has arrived, so it cannot come after
   *  the commit, which clears the hold itself. */
  async release(): Promise<void> {
    this.next = null;
    this.holds = false;
    while (this.flying) await this.flying;
  }

  private pump(): void {
    if (this.flying || !this.next) return;
    const { value } = this.next;
    this.next = null;
    this.flying = this.send(value)
      .catch((e: unknown) => {
        if (value !== null && this.holds) this.refused(e);
      })
      .then(() => {
        // A refused value is no longer held either.
        window.dispatchEvent(new Event(EFFECT_HELD_EVENT));
        this.flying = null;
        this.pump();
      });
  }
}
