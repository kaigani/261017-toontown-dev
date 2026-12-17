// A slider's drag before its commit (M7 C7.2b, design note reviews/M7-design-effects-window.md §2, §5.1; ruling G-46 item
// 1): its press, whose number the kernel gives and the release names, then its values as `fx_preview`, the newest only,
// and at last the command itself, or nothing. One call at a time, in this order, so the kernel has the press before a
// value, the values before the release, and a release before the next press. The Camera view's scene answers show a held
// value, so the view is told to ask again each time the kernel has taken or dropped one. Pure but for the host's calls
// and that notice.

import type { FxPreview } from '../ipc/engine';

/** The window's notice that the kernel's held value is another one: a Camera view asks for its scene again. */
export const EFFECT_HELD_EVENT = 'tt-effect-held';
/** The page holds another value, which the kernel has not taken yet: a view that shows the final renderer's picture says
 *  that it is updating, until it has asked after the last `EFFECT_HELD_EVENT` (ruling G-47 item 4). */
export const EFFECT_HOLDING_EVENT = 'tt-effect-holding';

/** What `EFFECT_HELD_EVENT` says: whether the value the kernel has now is the page's newest. */
export interface EffectHeldNotice {
  newest: boolean;
}

/** The number of no press: a release that names it is refused, as one whose effect changed. */
const NO_PRESS = 0;

interface Call {
  kind: 'press' | 'value' | 'commit';
  /** False while what the same press of the button makes the page do (a field left with a typed value) may come first. */
  ready: boolean;
  run: () => Promise<void>;
}

export class HeldEffect {
  private flying = false;
  private queue: Call[] = [];
  private holds = false;
  private number = NO_PRESS;

  constructor(
    /** The host's call; it answers a press's number. */
    private readonly send: (value: FxPreview | null) => Promise<number | null>,
    /** The kernel refused a held value: the release would be refused so. */
    private readonly refused: (e: unknown) => void = () => undefined,
  ) {}

  /** The drag's press: the kernel keeps the effect as it finds it now, and the release is compared with that. */
  press(effectId: string, frame: number): void {
    const call: Call = {
      kind: 'press',
      ready: false,
      run: async () => {
        this.number = NO_PRESS;
        this.number = (await this.send({ effectId, frame, press: true })) ?? NO_PRESS;
      },
    };
    this.queue.push(call);
    setTimeout(() => {
      call.ready = true;
      this.pump();
    }, 0);
  }

  /** Holds `value`: at once, or when the calls before it are answered, with what was held last by then. */
  hold(value: FxPreview): void {
    this.holds = true;
    this.value(value);
  }

  /** Nothing is held from now on (Escape, the surface going). */
  drop(): void {
    if (!this.holds) return;
    this.holds = false;
    this.value(null);
  }

  /** The release: no value is sent any more, and `commit` runs with the press's number once the kernel has answered what
   *  is before it. It answers its refusal, or null when it was taken. */
  release(commit: (press: number) => Promise<string | null>): Promise<string | null> {
    this.holds = false;
    this.unsent();
    return this.commit(async () => {
      const refusal = await commit(this.number);
      this.number = NO_PRESS;
      // The kernel holds nothing after a refused release either, and no change of the document says so; and a value taken
      // back unsent is waited for no more.
      this.tell();
      return refusal;
    }, false);
  }

  /** Another command of the same page, in its turn: before a press the same press of the button made. */
  own(commit: () => Promise<string | null>): Promise<string | null> {
    return this.commit(commit, true);
  }

  private commit(run: () => Promise<string | null>, beforePress: boolean): Promise<string | null> {
    return new Promise((done, failed) => {
      const call: Call = { kind: 'commit', ready: true, run: () => run().then(done, failed) };
      const at = beforePress ? this.queue.findIndex((c) => !c.ready) : -1;
      this.queue.splice(at < 0 ? this.queue.length : at, 0, call);
      this.pump();
    });
  }

  private value(value: FxPreview | null): void {
    this.unsent();
    window.dispatchEvent(new Event(EFFECT_HOLDING_EVENT));
    this.queue.push({
      kind: 'value',
      ready: true,
      run: async () => {
        try {
          await this.send(value);
        } catch (e) {
          if (value !== null && this.holds) this.refused(e);
        }
        // A refused value is no longer held either.
        this.tell();
      },
    });
    this.pump();
  }

  /** Takes back the last value, if it is still here. */
  private unsent(): void {
    if (this.queue.at(-1)?.kind === 'value') this.queue.pop();
  }

  private tell(): void {
    const detail: EffectHeldNotice = { newest: !this.queue.some((c) => c.kind === 'value') };
    window.dispatchEvent(new CustomEvent(EFFECT_HELD_EVENT, { detail }));
  }

  private pump(): void {
    if (this.flying || this.queue[0]?.ready !== true) return;
    const call = this.queue.shift();
    if (!call) return;
    this.flying = true;
    void call
      .run()
      // A refused press has no number: its release is refused, and says so.
      .catch(() => undefined)
      .then(() => {
        this.flying = false;
        this.pump();
      });
  }
}
