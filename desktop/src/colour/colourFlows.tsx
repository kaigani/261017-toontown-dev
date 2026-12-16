// The colour commands that collect a value first (03 §3, §4, §5; M7 design note 3 §3.4): the name prompts, Delete
// Palette's confirmation, the import and export dialogs, Add Texture's file and Replace Uses' colour. The panel's buttons,
// its context menu and the menu bar reach them through the actions' `perform`; a reference that already holds the value
// (an agent's, a test's) runs as it is.
import type { EngineApi, Envelope } from '../ipc';
import type { DialogsApi } from '../shell/dialogsApi';
import type { MessagesApi } from '../shell/messagesApi';
import type { ShellServices } from '../state/context';
import { TextDialog } from '../timeline/dialogs';
import { BusyLine, ExportChooser, MissingDialog, ReplaceDialog } from './colourDialogs';
import { freeName, parsePalette, parsePaletteList } from './colourModel';

type Params = Record<string, unknown>;

export interface ColourFlowContext {
  readonly services: ShellServices;
  readonly dialogs: DialogsApi;
  readonly messages: MessagesApi;
  /** Runs a command; a failure is surfaced except the codes in `handled`. */
  run(command: string, params: Params, handled?: readonly string[]): Promise<Envelope>;
  /** Sends a typed value: the envelope and the refusal's line (ruling E-53). */
  sendTyped(command: string, params: Params): Promise<{ env: Envelope; refusal: string | null }>;
}

const PALETTE_FILTERS = [
  { name: 'Palette files', extensions: ['animpal'] },
  { name: 'All files', extensions: ['*'] },
];
const IMAGE_FILTERS = [
  { name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'bmp', 'gif', 'tif', 'tiff', 'webp'] },
  { name: 'All files', extensions: ['*'] },
];
/** Where Add Texture's file choice opens: the last folder a texture came from (03 §5.2), kept with the window state. */
const TEXTURE_FOLDER_KEY = 'tt.colour.textureFolder';

function folderOf(path: string): string {
  const cut = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return cut > 0 ? path.slice(0, cut) : path;
}

/** A texture's image file (Add Texture, Replace image): the choice opens in the last folder a texture came from, which
 *  it then remembers; null when the choice is cancelled. */
export async function chooseImage(engine: EngineApi, title: string): Promise<string | null> {
  let folder: string | undefined;
  try {
    folder = localStorage.getItem(TEXTURE_FOLDER_KEY) ?? undefined;
  } catch {
    folder = undefined;
  }
  const path = await engine
    .pickPath({ kind: 'open', title, filters: IMAGE_FILTERS, ...(folder ? { defaultPath: folder } : {}) })
    .catch(() => null);
  if (!path) return null;
  try {
    localStorage.setItem(TEXTURE_FOLDER_KEY, folderOf(path));
  } catch {
    // A window without storage opens the system's default folder next time.
  }
  return path;
}

/** A query's answer, or undefined when it is refused or fails (the caller shows what it has). Each caller names its
 * query as a literal `engine.run('id', ...)`, the call site the parity gate reads (D-35). */
export async function answerOf(call: { readonly done: Promise<Envelope> }): Promise<unknown> {
  try {
    const env = await call.done;
    return env.status === 'ok' ? env.result : undefined;
  } catch {
    return undefined;
  }
}

/** A name prompt whose OK sends the command while it stays open: a refused name (`colour.nameEmpty`,
 *  `colour.nameExists`) keeps it open with the text and the reason under the field (E-53). */
export async function named(
  cx: ColourFlowContext,
  id: string,
  title: string,
  initial: string,
  command: string,
  params: Params,
  /** Filled with the name that was sent, for a question that goes back to it. */
  typed?: { name: string },
): Promise<Envelope | null> {
  let sent: Envelope | null = null;
  const name = await cx.dialogs.open<string>(title, (close) => (
    <TextDialog
      id={id}
      title={title}
      label="Name"
      initial={initial}
      command={command}
      submit={async (n) => {
        if (typed) typed.name = n;
        const answer = await cx.sendTyped(command, { ...params, name: n });
        sent = answer.env;
        return answer.refusal;
      }}
      onDone={close}
    />
  ));
  return name === null ? null : sent;
}

function busy(cx: ColourFlowContext, id: string, title: string, line: string, work: () => Promise<Envelope>) {
  return cx.dialogs.open<Envelope>(title, (close) => (
    <BusyLine id={id} title={title} line={line} work={work} close={close} />
  ));
}

export interface Missing {
  readonly colourId: string;
  readonly drawingIds: readonly string[];
  readonly recoverable: boolean;
  readonly recordedPaletteName: string | null;
}

function parseMissing(v: unknown): Missing[] {
  const list = typeof v === 'object' && v !== null ? (v as Params)['missing'] : null;
  if (!Array.isArray(list)) return [];
  return list.flatMap((m: unknown) => {
    if (typeof m !== 'object' || m === null) return [];
    const o = m as Params;
    if (typeof o['colourId'] !== 'string' || !Array.isArray(o['drawingIds'])) return [];
    const name = o['recordedPaletteName'];
    return [
      {
        colourId: o['colourId'],
        drawingIds: o['drawingIds'].filter((d): d is string => typeof d === 'string'),
        recoverable: o['recoverable'] === true,
        recordedPaletteName: typeof name === 'string' ? name : null,
      },
    ];
  });
}

/** The flow of `command`, or null when the command has none (it then runs as it is). */
export function colourFlow(
  command: string,
  p: Params,
  cx: ColourFlowContext,
): Promise<Envelope | null> | null {
  switch (command) {
    case 'colour.palette.create':
      if (p['name'] !== undefined && p['name'] !== null) return null;
      return (async () => {
        // A name no palette has, a hidden one's included (the kernel refuses that too), from the names as they are now.
        const list = parsePaletteList(
          await answerOf(cx.services.engine.run('colour.palette.list', { includeHidden: true })),
        );
        const suggested = freeName('Palette', list?.palettes.map((x) => x.name) ?? []);
        return named(cx, 'colour.newPalette', 'New Palette', suggested, command, p);
      })();
    case 'colour.palette.rename':
    case 'colour.style.rename': {
      if (p['name'] !== undefined) return null;
      return (async () => {
        const list = parsePaletteList(await answerOf(cx.services.engine.run('colour.palette.list', {})));
        const palette = list?.palettes.find((x) => x.id === p['paletteId']);
        const current =
          command === 'colour.palette.rename'
            ? palette?.name
            : palette?.styles.find((s) => s.id === p['styleId'])?.name;
        // Literal ids and titles: the D-44 inventory (scripts/c43_d44_coverage.py) reads each prompt from here.
        return command === 'colour.palette.rename'
          ? named(cx, 'colour.renamePalette', 'Rename Palette', current ?? '', command, p)
          : named(cx, 'colour.renameStyle', 'Rename Style', current ?? '', command, p);
      })();
    }
    case 'colour.palette.delete': {
      if (p['confirm'] === true) return null;
      return (async () => {
        // The kernel names what goes (the palette, its styles, the colours' uses) in its confirmation answer.
        const asked = await cx.run(command, { ...p });
        if (asked.status !== 'needs_confirmation') return asked;
        const c = asked.result as { summary?: unknown } | undefined;
        const summary = typeof c?.summary === 'string' ? c.summary : 'Delete the palette and all its styles?';
        const a = await cx.messages.show({
          severity: 'question',
          messageId: 'colour.deletePalette',
          title: 'Delete Palette',
          text: summary,
          // A destructive question defaults to Cancel (D-49).
          buttons: [
            { id: 'delete', label: 'Delete', role: 'destructive' },
            { id: 'cancel', label: 'Cancel', role: 'cancel' },
          ],
        });
        return a.button === 'delete' ? cx.run(command, { ...p, confirm: true }) : null;
      })();
    }
    case 'colour.palette.import': {
      if (typeof p['path'] === 'string') return null;
      return (async () => {
        const path = await cx.services.engine
          .pickPath({ kind: 'open', title: 'Import Palette', filters: PALETTE_FILTERS })
          .catch(() => null);
        if (!path) return null;
        // A palette id the project already has imports as a copy: the GUI default (03 §3.6 item 4).
        const env = await busy(cx, 'colour.import', 'Import Palette', `Importing ${path}…`, () =>
          cx.run(command, { ...p, path, onIdConflict: 'copy' }),
        );
        return env;
      })();
    }
    case 'colour.palette.export': {
      if (typeof p['path'] === 'string' && Array.isArray(p['paletteIds'])) return null;
      return (async () => {
        const list = parsePaletteList(await answerOf(cx.services.engine.run('colour.palette.list', {})));
        const visible = list?.palettes.filter((x) => !x.hidden) ?? [];
        const initial: string[] = list?.currentPaletteId ? [list.currentPaletteId] : [];
        const ids = await cx.dialogs.open<string[]>('Export Palette', (close) => (
          <ExportChooser palettes={visible} initial={initial} close={close} />
        ));
        if (!ids || ids.length === 0) return null;
        // The system save choice asks before it returns an existing file, and its No keeps the choice open (03 §3.7's
        // "No returns to the choice"). One replacement decision per operation (ruling D-49 item 1): the path it
        // returns is written with `overwrite: true` and no second question; `colour.fileExists` stays the agents'.
        const path = await cx.services.engine
          .pickPath({ kind: 'save', title: 'Export Palette', filters: PALETTE_FILTERS })
          .catch(() => null);
        if (!path) return null;
        return busy(cx, 'colour.exporting', 'Export Palette', `Writing ${path}…`, () =>
          cx.run(command, { paletteIds: ids, path, overwrite: true }),
        );
      })();
    }
    case 'colour.swatch.create': {
      if (p['kind'] !== 'texture' || p['value'] !== undefined) return null;
      return (async () => {
        const path = await chooseImage(cx.services.engine, 'Add Texture');
        if (!path) return null;
        return cx.run(command, { ...p, value: { image: path } });
      })();
    }
    case 'colour.recolour.apply': {
      if (typeof p['toColourId'] === 'string' || p['map'] !== undefined) return null;
      const from = p['fromColourId'];
      if (typeof from !== 'string') return null;
      return (async () => {
        const list = parsePaletteList(await answerOf(cx.services.engine.run('colour.palette.list', {})));
        const id = list?.currentPaletteId;
        const palette = id
          ? parsePalette(await answerOf(cx.services.engine.run('colour.palette.get', { paletteId: id })))
          : null;
        return cx.dialogs.open<Envelope>('Replace Uses of a Colour', (close) => (
          <ReplaceDialog swatches={palette?.swatches ?? []} from={from} cx={cx} close={close} />
        ));
      })();
    }
    case 'colour.missing.list':
      return (async () => {
        const missing = parseMissing(await answerOf(cx.services.engine.run('colour.missing.list', p)));
        return cx.dialogs.open<Envelope>('Missing Colours', (close) => (
          <MissingDialog missing={missing} cx={cx} close={close} />
        ));
      })();
    default:
      return null;
  }
}
