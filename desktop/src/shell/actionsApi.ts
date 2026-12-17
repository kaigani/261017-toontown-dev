// The actions API (M4 C4.1; ADR-0021): every GUI action ends in a command through the one engine entry point.
import { createContext, useContext } from 'react';

import type { Envelope } from '../ipc';
import type { Beside } from '../ipc/engine';
import type { Refusal } from './refusals';

/** Commands that replace or close the open project and take `onUnsaved` (01 §12.1 rule 3). */
export const DISCARDING = new Set([
  'project.create',
  'project.open',
  'project.close',
  'project.recovery.open',
  'project.backup.open',
  'app.quit',
]);

/** After this long without an answer, a running action offers Cancel (product value; tests use fake timers). */
export const BUSY_AFTER_MS = 400;

export interface ActionsApi {
  /** Performs a command as the user would: dialogs, unsaved-changes rule, jobs, errors surfaced. */
  perform(command: string, params?: Record<string, unknown>): Promise<Envelope | null>;
  /** Runs a command with no dialog; failures are surfaced (except the codes in `handled`, which the caller shows itself,
   *  such as a rename field's `pen.nameExists` under the field); long actions offer Cancel. `beside`: what
   *  the call carries beside its parameters (the colour editor's session, a slider's press; `RunOptions`). */
  run(
    command: string,
    params?: Record<string, unknown>,
    handled?: readonly string[] | ((code: string) => boolean),
    beside?: Beside,
  ): Promise<Envelope>;
  /** Reports a refused person's action that did not go through `run` (a key's refusal by the key dispatch, a
   *  gesture's): the status line (ruling D-87; `refusals.ts`); answers whether the error was a refusal. */
  refused(error: Refusal | undefined, commandId: string): boolean;
  /** Sends a value the person typed in an editor or a dialog field (an element name, a note, a colour) to the kernel,
   *  which decides (ruling E-53): null when it was taken; else the refusal's line, which the status line shows too
   *  (D-87), so the editor can stay open with the text for the person to correct. Any other failure is surfaced as
   *  `run` surfaces it, and answered as its message. */
  submitTyped(command: string, params: Record<string, unknown>, beside?: Beside): Promise<string | null>;
}

/** A running action that offers Cancel. */
export interface Busy {
  readonly title: string;
  readonly token: string | null;
}

export const ActionsContext = createContext<ActionsApi | null>(null);

export function useActions(): ActionsApi {
  const a = useContext(ActionsContext);
  if (!a) throw new Error('useActions outside ActionsProvider');
  return a;
}

/** Commands that are queries (never cancellable, never wait overlays). */
export function isQuery(command: string): boolean {
  return /\.(get|list|status)$/.test(command) || command === 'app.state.get';
}
