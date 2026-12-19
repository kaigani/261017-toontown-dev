// The action router (M4 C4.1; ADR-0021): every GUI action (a menu item, a toolbar button, a shortcut, a dialog's
// OK) ends in a command invocation through the one engine entry point, with the parameters an agent would send
// (gesture equivalence, 11 §2). Commands that need parameters the user must give open a dialog first (01 §0);
// commands that would discard the open project apply the unsaved-changes rule (01 §3.5); jobs show a progress window
// with Cancel (`job.cancel`); a long action shows Cancel for its request (request cancellation, ADR-0020 decision 8),
// which never cancels a job.
import { colourFlow } from '../colour/colourFlows';
import { effectFlow, effectMade, particlesTold } from '../effects/effectFlows';
import { soundFlow } from '../soundEditor/soundFlows';
import { settleColourEditor } from '../colour/settleEditor';
import type { Envelope } from '../ipc';
import type { Beside } from '../ipc/engine';
import type { ShellServices } from '../state/context';
import type { AppState } from '../state/types';
import { BUSY_AFTER_MS, DISCARDING, isQuery, type ActionsApi, type Busy } from './actionsApi';
import { NamePrompt } from './dialogs';
import type { DialogsApi } from './dialogsApi';
import type { MessagesApi } from './messagesApi';
import { commandLabel } from './commandLabel';
import { refusalLine } from './refusals';
import { AboutDialog, BackupsDialog, CheckProjectDialog, ProjectInfoDialog } from './infoDialogs';
import { JobProgress, NewProjectDialog, ProjectPropertiesDialog } from './projectForms';
import { ToolbarSheet } from './toolbarSheet';
import {
  ColoursDialog,
  NewElementsDialog,
  NumberDialog,
  TextDialog,
  TransferOptionsDialog,
} from '../timeline/dialogs';
import { parseTransferOptions, type TransferOptions } from '../timeline/model';
import { PointPasteDialog } from '../functionEditor/PointPasteDialog';
import {
  copiedKeyframe,
  skippedLine,
  targetPivots,
  type PointPasteOptions,
} from '../functionEditor/pointPaste';
import { requestPlotView, steppedZoom } from '../functionEditor/plotView';
import { actedSurface } from './actedSurface';
import { maxZoom } from '../timeline/geometry';
import { ChannelCutDialog } from '../functionEditor/ChannelCutDialog';
import { keyedChannels, stagingCut } from '../functionEditor/channelCut';
import { sceneFamilyChosen } from '../canvas/toolFamily';
import { showPropertiesPage } from '../panels/propertiesPage';
import type { CompletedRef } from '../timeline/dialogOpen';

/** The engine's own failures, which a typed value's submission leaves to the failure path (E-82 items 5 and 8). */
const ENGINE_FAILURES: ReadonlySet<string> = new Set(['internal', 'command.timeout']);

/** The file a refusal names when a program outside the lock protocol keeps a lock file open (ruling D-86 item 1;
 *  SI-200: `fs.ioError`, `reason: "lockFileInUse"`), or null for any other answer. */
export function lockFileInUse(env: Envelope | null): string | null {
  const e = env?.status === 'error' ? env.error : undefined;
  const d = (e?.details ?? {}) as Record<string, unknown>;
  return e?.code === 'fs.ioError' && d['reason'] === 'lockFileInUse' && typeof d['path'] === 'string'
    ? d['path']
    : null;
}

function jobIdOf(env: Envelope): string | null {
  const r = env.result as Record<string, unknown> | undefined;
  const id = r?.['jobId'];
  return typeof id === 'string' && id !== 'dryRun' ? id : null;
}

const PACKAGE_FILTERS = [
  { name: 'Project packages', extensions: ['animpkg'] },
  { name: 'All files', extensions: ['*'] },
];

export function makeActions(
  services: ShellServices,
  messages: MessagesApi,
  dialogs: DialogsApi,
  state: () => AppState | undefined,
  setBusy: (b: Busy | null) => void,
  onQuit?: () => void,
): ActionsApi {
  /** Runs a command; a failure is surfaced, except the refusals in `handled` (a list of codes, or a rule over them),
   *  which the caller answers itself (D-44: Save As asks Replace / Cancel on `project.exists`, Save turns
   *  `project.readOnly` into Save As; surfacing them too showed an error box before the question). */
  const run = async (
    command: string,
    params: Record<string, unknown> = {},
    handled: readonly string[] | ((code: string) => boolean) = [],
    beside: Beside = {},
  ): Promise<Envelope> => {
    const isHandled = typeof handled === 'function' ? handled : (code: string) => handled.includes(code);
    const query = isQuery(command);
    const running = services.engine.run(command, params, {
      cancellable: !query,
      ...beside,
    });
    const busy = { shown: false };
    const timer = query
      ? null
      : setTimeout(() => {
          busy.shown = true;
          setBusy({ title: command, token: running.token });
        }, BUSY_AFTER_MS);
    const env = await running.done;
    if (timer) clearTimeout(timer);
    if (busy.shown) setBusy(null);
    const answered =
      (env.status === 'error' && env.error !== undefined && isHandled(env.error.code)) ||
      // The open flows ask the person about a lock file in use themselves (D-86 item 1).
      lockFileInUse(env) !== null;
    if (env.status !== 'ok' && env.status !== 'needs_confirmation' && !answered)
      await messages.failure(env, command);
    await effectMade(command, params, env, services.engine, messages);
    particlesTold(env, messages);
    return env;
  };

  /** Sends a value the person typed (ruling E-53): the envelope, and the refusal's line when the kernel refused it,
   *  else null. Every refusal of what was typed (a name, a note, a dialog's numbers: ruling E-82 items 5 and 8) goes to
   *  the status line and to the editor or dialog that stays open with it, never to a message box; only the engine's own
   *  failures (`internal`, `command.timeout`) take the failure path, which knows their lines. */
  const sendTyped = async (
    command: string,
    params: Record<string, unknown>,
    beside: Beside = {},
  ): Promise<{ env: Envelope; refusal: string | null }> => {
    const env = await run(command, params, (code) => !ENGINE_FAILURES.has(code), beside);
    if (env.status !== 'error' || ENGINE_FAILURES.has(env.error?.code ?? '')) {
      return {
        env,
        refusal: env.status === 'error' ? (env.error?.message ?? 'The value was not accepted.') : null,
      };
    }
    const line = refusalLine(env.error, command, true);
    if (!messages.refused(env.error, command, true)) {
      messages.status(`${commandLabel(command)}: ${env.error?.message ?? 'not possible here'}`, 'warning');
    }
    return { env, refusal: line ?? env.error?.message ?? 'The value was not accepted.' };
  };

  const waitJob = async (env: Envelope, title: string, cancellable: boolean): Promise<Envelope> => {
    const jobId = jobIdOf(env);
    if (!jobId || env.status !== 'ok') return env;
    const done = await dialogs.open<Envelope>(title, (close) => (
      <JobProgress services={services} jobId={jobId} title={title} cancellable={cancellable} close={close} />
    ));
    const final = done ?? env;
    if (final.status !== 'ok') {
      if (lockFileInUse(final) === null) await messages.failure(final, title);
      return final;
    }
    // `job.wait` answers `ok` with the job's record: a job that failed is a failure the user is told about (01 §9.5),
    // with the job's own error; a cancelled job is the user's choice, shown on the status line (SI-111).
    const record = final.result as { state?: unknown; error?: Envelope['error'] } | undefined;
    if (record?.state === 'failed') {
      const failed: Envelope = {
        ...final,
        status: 'error',
        error: record.error ?? { code: 'job.failed', message: 'The job failed.' },
      };
      if (lockFileInUse(failed) === null) await messages.failure(failed, title);
      return failed;
    }
    if (record?.state === 'cancelled') messages.status(`${title}: cancelled`);
    return final;
  };

  const pick = (kind: 'open' | 'save' | 'folder', title: string, filters = PACKAGE_FILTERS) =>
    services.engine.pickPath({ kind, title, filters }).catch(() => null);
  /** An element's fields (`element.get`), or none when the read fails: what a dialog that edits them starts from. */
  const readElement = async (elementId: string): Promise<Record<string, unknown>> => {
    try {
      const env = await services.engine.run('element.get', { elementId }).done;
      const r: unknown = env.status === 'ok' ? env.result : null;
      return typeof r === 'object' && r !== null ? (r as Record<string, unknown>) : {};
    } catch {
      return {};
    }
  };

  /** A looped node's cycle length (`anim.node.get`'s `loop.cycleLength`), or null when it is not looped or the read
   *  fails: the Stretch dialog's default (05 §8.4). */
  const readCycle = async (nodeId: string): Promise<number | null> => {
    try {
      const env = await services.engine.run('anim.node.get', { nodeId }).done;
      const r: unknown = env.status === 'ok' ? env.result : null;
      const loop = typeof r === 'object' && r !== null ? (r as Record<string, unknown>)['loop'] : null;
      const c =
        typeof loop === 'object' && loop !== null ? (loop as Record<string, unknown>)['cycleLength'] : null;
      return typeof c === 'number' && c >= 1 ? c : null;
    } catch {
      return null;
    }
  };

  /** Save As with the native location choice; null when the user cancels the choice. */
  const saveAs = async (): Promise<Envelope | null> => {
    const path = await pick('save', 'Save As');
    if (!path) return null;
    // Ruling D-49 item 1 (C43B-R3-01): one replacement decision per operation (01 §9.5). The native save picker asks
    // whether to replace an existing file itself on Windows and macOS (reviews/M4-design-dialogs.md §1), so its path
    // is saved over without a second question; the kernel's `project.exists` refusal stays for agents.
    const env = await run('project.saveAs', { path, onExists: 'overwrite' });
    return waitJob(env, 'Saving', false);
  };

  const save = async (): Promise<Envelope | null> => {
    if (!state()?.project?.path) return saveAs();
    const env = await run('project.save', {}, ['project.readOnly']);
    if (env.status === 'error' && env.error?.code === 'project.readOnly') return saveAs();
    return waitJob(env, 'Saving', false);
  };

  /** The unsaved-changes rule (01 §3.5): `fail` when clean, otherwise Save / Don't Save / Cancel. */
  const unsaved = async (): Promise<'fail' | 'discard' | null> => {
    const p = state()?.project;
    if (!p || (!p.dirty && !p.globalLibraryDirty)) return 'fail';
    const a = await messages.show({
      severity: 'question',
      messageId: 'project.unsavedChanges',
      title: 'Unsaved changes',
      text: `Save the changes to "${p.name}"?`,
      buttons: [
        { id: 'save', label: 'Save', role: 'default' },
        { id: 'discard', label: "Don't Save", role: 'destructive' },
        { id: 'cancel', label: 'Cancel', role: 'cancel' },
      ],
    });
    if (a.button === 'cancel') return null;
    if (a.button === 'discard') return 'discard';
    const saved = await save();
    // A failed save or a cancelled location choice aborts the operation (01 §3.5).
    return saved?.status === 'ok' ? 'fail' : null;
  };

  const prompt = (
    id: string,
    title: string,
    label: string,
    initial: string,
    submitLabel: string,
    command: string,
  ) =>
    dialogs.open<string>(title, (close) => (
      <NamePrompt
        id={id}
        title={title}
        label={label}
        initial={initial}
        submitLabel={submitLabel}
        command={command}
        validate={(n) => (n.trim() ? null : 'A name cannot be empty.')}
        close={close}
      />
    ));

  /** Runs an open flow; when it is refused because a program outside the lock protocol keeps a lock file open
   *  (D-86 item 1), the person is told which file and may try again (the project and its lock are unchanged). */
  const withLockRetry = async (attempt: () => Promise<Envelope | null>): Promise<Envelope | null> => {
    for (;;) {
      const env = await attempt();
      const path = lockFileInUse(env);
      if (path === null) return env;
      const a = await messages.show({
        severity: 'warning',
        messageId: 'project.lockFileInUse',
        title: 'Lock file in use',
        text:
          `Another program has the project's lock file open: ${path}. The project was not changed. ` +
          'Close that program, or wait for it to finish, then try again.',
        buttons: [
          { id: 'retry', label: 'Try Again', role: 'default' },
          { id: 'cancel', label: 'Cancel', role: 'cancel' },
        ],
      });
      if (a.button !== 'retry') return env;
    }
  };

  /** A generic view command on the function editor's plot: its zoom through `anim.functionEditor.view.set`, its pan
   *  the panel's own (F-104 item 2). The plot does not rotate. */
  /** View › Zoom In / Zoom Out on the Timeline (04 line 650): its zoom ladder stepped, within its ends. */
  const timelineZoom = async (steps: number): Promise<Envelope | null> => {
    const got = await services.engine.run('timeline.view.set', {}).done;
    if (got.status !== 'ok') return got;
    const now = (got.result as { zoomLevel?: unknown }).zoomLevel;
    const level = typeof now === 'number' ? now : 0;
    const next = Math.min(maxZoom(), Math.max(0, level + Math.round(steps)));
    return next === level ? got : run('timeline.view.set', { zoomLevel: next });
  };

  const plotView = async (command: string, p: Record<string, unknown>): Promise<Envelope | null> => {
    if (command === 'view.rotation.set') {
      messages.status("The function editor's plot does not rotate.", 'warning');
      return null;
    }
    if (command === 'view.pan.set') {
      if (p['atPointer'] === true) requestPlotView({ centreOnPointer: true });
      return null;
    }
    if (command === 'view.transform.reset') {
      const parts = Array.isArray(p['parts']) ? (p['parts'] as unknown[]) : ['zoom', 'rotation', 'pan'];
      if (parts.includes('pan') || parts.includes('zoom')) requestPlotView({ clearPan: true });
      if (parts.includes('zoom')) return run('anim.functionEditor.view.set', { fit: true });
      if (!parts.includes('pan')) messages.status("The function editor's plot does not rotate.", 'warning');
      return null;
    }
    // view.zoom.set: table steps on both axes, or an absolute factor; the plot's own pan is dropped (the zoom is about
    // the plot's fitted view).
    const got = await services.engine.run('anim.functionEditor.get', {}).done;
    const view =
      (got.status === 'ok' ? (got.result as { view?: Record<string, unknown> }).view : undefined) ?? {};
    const zx = typeof view['zoomX'] === 'number' ? view['zoomX'] : 1;
    const zy = typeof view['zoomY'] === 'number' ? view['zoomY'] : 1;
    const steps = typeof p['steps'] === 'number' ? p['steps'] : null;
    const zoom = typeof p['zoom'] === 'number' ? p['zoom'] : null;
    requestPlotView({ clearPan: true });
    return run('anim.functionEditor.view.set', {
      zoomX: zoom ?? steppedZoom(zx, steps ?? 0),
      zoomY: zoom ?? steppedZoom(zy, steps ?? 0),
    });
  };

  const perform = async (command: string, params: Record<string, unknown> = {}): Promise<Envelope | null> => {
    const p: Record<string, unknown> = { ...params };
    if (DISCARDING.has(command) && p['onUnsaved'] === undefined) {
      // An open colour editor commits what it shows first, and the state is read again: the question is asked of the
      // document with that edit in it (M7 ruling G-25 item 11).
      if (await settleColourEditor(services.engine, run)) await services.store.refresh(['appState']);
      const choice = await unsaved();
      if (choice === null) return null;
      if (choice === 'discard') p['onUnsaved'] = 'discard';
    }
    // The generic view commands with no view named go to the surface the person last acted in (01 lines 584-585; ruling
    // F-108 item 2, `actedSurface.ts`): the function editor's plot (05 line 851; F-104 item 2, `functionEditor/
    // plotView.ts`); the Timeline for zoom in and out (04 line 650); otherwise the active view window, as the kernel
    // routes them. The menu's items and their keys both arrive here.
    const generic =
      p['viewId'] === undefined &&
      (command === 'view.zoom.set' ||
        command === 'view.transform.reset' ||
        command === 'view.rotation.set' ||
        command === 'view.pan.set');
    // The colour commands that collect a value first (M7 design note 3 §3.4).
    const colour = colourFlow(command, p, { services, dialogs, messages, run, sendTyped });
    if (colour) return colour;
    // A new effect's page, and the presets that collect a value first (M7 design note 5 §3, §5.3).
    const effect = effectFlow(command, p, { services, dialogs, messages, run, sendTyped });
    if (effect) return effect;
    // Edit Sound while the editor holds another element's edits (SI-288; M8 design note 6 §1).
    const sound = soundFlow(command, p, { services, dialogs, messages, run, sendTyped });
    if (sound) return sound;
    if (generic && actedSurface() === 'functionEditor') return plotView(command, p);
    if (
      generic &&
      actedSurface() === 'timeline' &&
      command === 'view.zoom.set' &&
      typeof p['steps'] === 'number'
    )
      return timelineZoom(p['steps']);
    switch (command) {
      case 'project.create': {
        if (p['name'] === undefined) {
          const chosen = await dialogs.open<Record<string, unknown>>('New Project', (close) => (
            <NewProjectDialog services={services} close={close} />
          ));
          if (!chosen) return null;
          Object.assign(p, chosen);
        }
        return withLockRetry(() => run('project.create', p));
      }
      case 'project.open': {
        if (p['path'] === undefined) {
          const path = await pick('open', 'Open Project');
          if (!path) return null;
          p['path'] = path;
        }
        return withLockRetry(async () => waitJob(await run('project.open', p), 'Opening project', true));
      }
      case 'project.recovery.open':
        return withLockRetry(async () => waitJob(await run(command, p), 'Recovering project', true));
      case 'project.save':
        return save();
      case 'project.saveAs':
        return p['path'] === undefined ? saveAs() : waitJob(await run(command, p), 'Saving', false);
      case 'app.quit': {
        const env = await run('app.quit', p);
        if (env.status === 'ok') onQuit?.();
        return env;
      }
      case 'workspace.create': {
        if (p['name'] === undefined) {
          const name = await prompt(
            'workspaceNew',
            'New Workspace',
            'Name',
            'User Workspace',
            'Create',
            'workspace.create',
          );
          if (!name) return null;
          p['name'] = name;
        }
        return run(command, p);
      }
      case 'workspace.rename': {
        const current = state()?.workspace.name ?? '';
        if (p['name'] === undefined) p['name'] = current;
        if (p['newName'] === undefined) {
          const name = await prompt(
            'workspaceRename',
            'Rename Workspace',
            'New name',
            current,
            'Rename',
            'workspace.rename',
          );
          if (!name) return null;
          p['newName'] = name;
        }
        return run(command, p);
      }
      // The Element and Play menus' items that collect a value first (M5 C5.1b; view note section 7): the Timeline's
      // dialogs, for the current element where the item names none.
      case 'element.create': {
        if (p['type'] === undefined) {
          // The dialog sends its own reference (ruling E-53: a refused name keeps it open with the text).
          let sent: Envelope | null = null;
          const ref = await dialogs.open<CompletedRef>('New Elements', (close) => (
            <NewElementsDialog
              submit={async (r) => {
                const answer = await sendTyped(r.command, { ...p, ...r.params });
                sent = answer.env;
                return answer.refusal;
              }}
              onDone={close}
            />
          ));
          return ref ? sent : null;
        }
        return run(command, p);
      }
      // Animation › Stretch… (05 §8.4; design note 4 §3.8; D-44): the new duration of the current element's animation,
      // from its current duration. OK sends the command while the dialog stays open (E-85): taken, it closes; refused,
      // it stays with the value and the reason under the field (E-53). Cancel and Escape send nothing.
      case 'anim.stretch.apply': {
        if (p['duration'] === undefined) {
          const id = typeof p['nodeId'] === 'string' ? p['nodeId'] : state()?.element?.id;
          if (!id) return run(command, p);
          const current = await readElement(id);
          // The span the command re-times (05 §8.4): a looped node's cycle, else its duration.
          const cycle = await readCycle(id);
          const duration =
            cycle ?? (typeof current['duration'] === 'number' ? Math.max(1, current['duration']) : 1);
          let sent: Envelope | null = null;
          const render = (close: (n: number | null) => void) => (
            <NumberDialog
              id="animStretch"
              title="Stretch"
              label="New duration (frames)"
              initial={duration}
              min={1}
              max={100_000}
              command={command}
              submit={async (n) => {
                const answer = await sendTyped(command, { ...p, nodeId: id, duration: n });
                sent = answer.env;
                return answer.refusal;
              }}
              onDone={close}
            />
          );
          // The title written where the dialog opens (the D-44 inventory, scripts/c43_d44_coverage.py).
          const n = await dialogs.open<number>('Stretch', render);
          return n === null ? null : sent;
        }
        return run(command, p);
      }
      case 'element.rename':
      case 'element.note.set': {
        const key = command === 'element.rename' ? 'name' : 'text';
        if (p[key] === undefined) {
          const el = state()?.element;
          const id = typeof p['elementId'] === 'string' ? p['elementId'] : el?.id;
          if (!id) return run(command, p);
          const rename = command === 'element.rename';
          // The value the dialog edits (C51B-R1S-05; 04 lines 405-408): the element's name, or its note, read now.
          const current = await readElement(id);
          const note = typeof current['note'] === 'string' ? current['note'] : '';
          const name = typeof current['name'] === 'string' ? current['name'] : el?.id === id ? el.name : '';
          const update = !rename && note !== '';
          // The dialog sends the text itself (ruling E-53: the kernel decides; a refusal keeps it open).
          let sent: Envelope | null = null;
          const render = (close: (t: string | null) => void) => (
            <TextDialog
              id={rename ? 'timelineRename' : 'timelineNote'}
              title={rename ? 'Rename Element' : update ? 'Update Element Note' : 'Element Note'}
              label={rename ? 'Name' : 'Note (empty removes it)'}
              initial={rename ? name : note}
              command={command}
              multiline={!rename}
              submit={async (t) => {
                const answer = await sendTyped(command, { ...p, elementId: id, [key]: t });
                sent = answer.env;
                return answer.refusal;
              }}
              onDone={close}
            />
          );
          // Each title written where the dialog opens (the D-44 inventory, scripts/c43_d44_coverage.py).
          const text = rename
            ? await dialogs.open<string>('Rename Element', render)
            : update
              ? await dialogs.open<string>('Update Element Note', render)
              : await dialogs.open<string>('Element Note', render);
          return text === null ? null : sent;
        }
        return run(command, p);
      }
      case 'element.clone': {
        if (p['elementId'] === undefined) {
          const id = state()?.element?.id;
          if (id) p['elementId'] = id;
        }
        return run(command, p);
      }
      case 'element.colour.set': {
        if (!('marker' in p) && !('background' in p)) {
          // The element's own colours, read now (C51B-R1S-05): the dialog opens with them.
          const id = typeof p['elementId'] === 'string' ? p['elementId'] : state()?.element?.id;
          const current = id ? await readElement(id) : {};
          const own = (k: string): string => {
            const v = current[k];
            return typeof v === 'string' ? v : '';
          };
          let sent: Envelope | null = null;
          const chosen = await dialogs.open<Record<string, unknown>>('Element Colours', (close) => (
            <ColoursDialog
              marker={own('markerColour')}
              background={own('backgroundColour')}
              submit={async (colours) => {
                const answer = await sendTyped(command, { ...p, ...colours });
                sent = answer.env;
                return answer.refusal;
              }}
              onDone={close}
            />
          ));
          return chosen ? sent : null;
        }
        return run(command, p);
      }
      case 'app.frame.set':
      case 'timeline.currentFrame.set':
      case 'playback.range.set': {
        const field =
          command !== 'playback.range.set'
            ? p['frame'] === undefined
              ? 'frame'
              : null
            : 'start' in p && p['start'] === null
              ? 'start'
              : 'end' in p && p['end'] === null
                ? 'end'
                : null;
        if (field) {
          const title =
            field === 'frame'
              ? 'Change Current Frame'
              : field === 'start'
                ? 'Change Playback Start Frame'
                : 'Change Playback End Frame';
          const render = (close: (n: number | null) => void) => (
            <NumberDialog
              id={
                field === 'frame'
                  ? 'timelineCurrentFrame'
                  : field === 'start'
                    ? 'timelineRangeStart'
                    : 'timelineRangeEnd'
              }
              title={title}
              label={field === 'frame' ? 'Frame' : field === 'start' ? 'Start frame' : 'End frame'}
              initial={1}
              min={1}
              max={100_000}
              command={command}
              onDone={close}
            />
          );
          const n =
            field === 'frame'
              ? await dialogs.open<number>('Change Current Frame', render)
              : field === 'start'
                ? await dialogs.open<number>('Change Playback Start Frame', render)
                : await dialogs.open<number>('Change Playback End Frame', render);
          if (n === null) return null;
          p[field] = n;
        }
        return run(command, p);
      }
      // Paste Special and Cut Special in a cell context open the transfer-options dialog (04 §11.14; view note section 7):
      // OK stores the set for the operation (`timeline.transferOptions.set`) and runs it; Paste Special Again (`useLast`)
      // and an explicit set skip the dialog.
      case 'edit.pasteSpecial':
      case 'edit.cutSpecial': {
        // A motion point on the clipboard (05 §15; M6 C6.2b): Paste Special chooses the point's properties to paste
        // onto the selected point(s); the kernel applies it to the selected motion point.
        if (command === 'edit.pasteSpecial' && p['options'] === undefined && p['useLast'] !== true) {
          const clip = await services.engine.run('edit.clipboard.get', { includeData: true }).done;
          const content = clip.status === 'ok' ? (clip.result as { kind?: unknown } | null) : null;
          if (content?.kind === 'motionPoint') {
            const keyframe = copiedKeyframe(content);
            // F-87: the targets (the selected motion points) say which pivot rows apply to any of them.
            const read = services.engine.motionPoints
              ? await services.engine.motionPoints({}).catch(() => null)
              : null;
            const pivots = targetPivots(read);
            const options = await dialogs.open<PointPasteOptions>(
              'Paste Motion Point Properties',
              (close) => <PointPasteDialog keyframe={keyframe} pivots={pivots} onDone={close} />,
            );
            if (!options) return null;
            const env = await run(command, { ...p, options });
            // The targets a property skipped, as the kernel reports them, on the status line (F-87). A refusal is
            // the run's own refusal line (F-91).
            const line = env.status === 'ok' ? skippedLine(env.result) : null;
            if (line) messages.status(line, 'warning');
            return env;
          }
        }
        // Cut Special on pegs or elements (05 §15; M6 C6.2b): in the staging context it chooses the channels to cut
        // from the selected nodes (`anim.channel.cut`); the channels offered are those keyed on them.
        if (command === 'edit.cutSpecial' && p['options'] === undefined && p['context'] === undefined) {
          const sel = await services.engine.run('edit.selection.get', {}).done;
          const got = sel.status === 'ok' ? (sel.result as { context?: unknown; ids?: unknown }) : null;
          const ids = Array.isArray(got?.ids)
            ? got.ids.filter((x): x is string => typeof x === 'string')
            : [];
          if (
            stagingCut(got?.context, state()?.focusedPanel ?? null, sceneFamilyChosen()) &&
            ids.length > 0
          ) {
            const lists = await Promise.all(
              ids.map((nodeId) => services.engine.run('anim.key.list', { nodeId }).done),
            );
            const nodeIds = ids.filter((_, i) => lists[i]?.status === 'ok');
            if (nodeIds.length > 0) {
              const channels = keyedChannels(lists.map((l) => (l.status === 'ok' ? l.result : null)));
              const chosen = await dialogs.open<string[]>('Cut Channel Keys', (close) => (
                <ChannelCutDialog channels={channels} onDone={close} />
              ));
              if (!chosen) return null;
              return run('anim.channel.cut', { nodeIds, channels: chosen });
            }
          }
        }
        const ctx = typeof p['context'] === 'string' ? p['context'] : state()?.focusedPanel;
        if (p['options'] === undefined && p['useLast'] !== true && (ctx === 'timeline' || ctx === 'xsheet')) {
          const operation = command === 'edit.pasteSpecial' ? 'paste' : 'cut';
          const title = command === 'edit.pasteSpecial' ? 'Paste Special' : 'Cut Special';
          const render = (close: (o: TransferOptions | null) => void) => (
            <TransferOptionsDialog
              title={title}
              load={() =>
                services.engine
                  .run('timeline.transferOptions.get', { operation })
                  .done.then((env) => (env.status === 'ok' ? parseTransferOptions(env.result) : null))
              }
              onDone={close}
            />
          );
          const options =
            operation === 'paste'
              ? await dialogs.open<TransferOptions>('Paste Special', render)
              : await dialogs.open<TransferOptions>('Cut Special', render);
          if (!options) return null;
          const stored = await run('timeline.transferOptions.set', { operation, options });
          if (stored.status !== 'ok') return stored;
        }
        return run(command, p);
      }
      case 'workspace.delete': {
        if (p['name'] === undefined) p['name'] = state()?.workspace.name ?? '';
        return run(command, p);
      }
      case 'workspace.export':
      case 'keymap.export': {
        if (command === 'workspace.export' && p['name'] === undefined)
          p['name'] = state()?.workspace.name ?? '';
        if (p['path'] === undefined) {
          const path = await pick(
            'save',
            command === 'keymap.export' ? 'Export Keymap' : 'Export Workspace',
            [{ name: 'JSON', extensions: ['json', 'ttworkspace'] }],
          );
          if (!path) return null;
          p['path'] = path;
          p['onExists'] = 'overwrite';
        }
        return run(command, p);
      }
      case 'workspace.import':
      case 'keymap.import': {
        if (p['path'] === undefined) {
          const path = await pick(
            'open',
            command === 'keymap.import' ? 'Import Keymap' : 'Import Workspace',
            [{ name: 'JSON', extensions: ['json', 'ttworkspace'] }],
          );
          if (!path) return null;
          p['path'] = path;
          if (command === 'workspace.import') p['onExists'] = 'rename';
        }
        return run(command, p);
      }
      // The result dialogs of the File and Help menus (ruling D-30, group 1): each reads its query when it opens.
      case 'app.info.get':
        await dialogs.open<null>('About Toontown', (close) => (
          <AboutDialog
            services={services}
            close={() => {
              close(null);
            }}
          />
        ));
        return null;
      case 'project.info.get':
        await dialogs.open<null>('Project Info', (close) => (
          <ProjectInfoDialog
            services={services}
            close={() => {
              close(null);
            }}
          />
        ));
        return null;
      case 'doc.validate':
        if (Object.keys(p).length > 0) return run(command, p);
        await dialogs.open<null>('Check Project', (close) => (
          <CheckProjectDialog
            services={services}
            close={() => {
              close(null);
            }}
          />
        ));
        return null;
      case 'project.backup.open':
        if (p['backupId'] !== undefined) return run(command, p);
        await dialogs.open<null>('Open Backup', (close) => (
          <BackupsDialog
            services={services}
            {...(p['onUnsaved'] === 'discard' ? { onUnsaved: 'discard' as const } : {})}
            close={() => {
              close(null);
            }}
          />
        ));
        return null;
      case 'window.toolbar.items.set': {
        // Window › Customize Toolbar…: the sheet stages the items; Apply sends them (01 §5.7; design note 1 §7).
        if (p['items'] === undefined) {
          const chosen = await dialogs.open<Record<string, unknown>>('Customize Toolbar', (close) => (
            <ToolbarSheet services={services} close={close} />
          ));
          if (!chosen) return null;
          Object.assign(p, chosen);
        }
        return run(command, p);
      }
      case 'project.properties.set': {
        if (Object.keys(p).length === 0) {
          const chosen = await dialogs.open<Record<string, unknown>>('Project Properties', (close) => (
            <ProjectPropertiesDialog services={services} close={close} />
          ));
          if (!chosen) return null;
          Object.assign(p, chosen);
        }
        return run(command, p);
      }
      // Previous / Next Motion Point (or any person's motion point selection by an action): the point's page comes
      // forward (F-101 item 2).
      case 'anim.path.point.select': {
        const env = await run(command, p);
        if (env.status === 'ok') showPropertiesPage('motionPoint', services.engine);
        return env;
      }
      // Select Current Camera (F-102 item 6): the camera is selected in the views and the Timeline and made current; its
      // page (the Element page, the camera's fields) comes forward. One rule with F-101 item 2 (propertiesPage.ts).
      case 'anim.camera.select': {
        const env = await run(command, p);
        if (env.status === 'ok') showPropertiesPage('element', services.engine);
        return env;
      }
      default:
        return run(command, p);
    }
  };

  return {
    perform,
    run,
    refused: (error, commandId) => messages.refused(error, commandId),
    submitTyped: async (command, params, beside) => (await sendTyped(command, params, beside)).refusal,
  };
}
