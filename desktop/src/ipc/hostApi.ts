// Typed host API. UI code depends on this interface only, never on a transport or on the Tauri packages.
//
// Product calls cross as JSON text in both directions (ADR-0012): arguments are sent as `{json: <text>}` written by
// `stringifyWireJson`, and the host answers with JSON text (a UTF-8 body or a string), rejects with the JSON text of
// an `ErrorInfo`, and emits events as JSON text. Text is parsed losslessly (64-bit integers survive as bigint) and
// validated against the generated schemas. A transport that hands over objects instead (in-process test doubles)
// goes through `certify`: plain data only, structured-clone-able (no Proxy), snapshotted, validated.
import { createEngineApi, type EngineApi } from './engine';
import { certify, type Schema } from './schema';
import { createBenchApi, createSpikeApi, type BenchApi, type SpikeApi } from './spikeApi';
import type { HostTransport, Unlisten } from './transport';
import type { EngineInfo, ErrorInfo, MenuCommandEvent, PingRequest, PingResponse } from './types';
import { certifyWireText, decodeWireBytes, stringifyWireJson } from './wireJson';
import {
  engineInfoSchema,
  errorInfoSchema,
  isEngineInfo,
  isErrorInfo,
  isMenuCommandEvent,
  isPingResponse,
  menuCommandEventSchema,
  pingResponseSchema,
  WIRE,
} from './wireSchemas';

export const MENU_COMMAND_EVENT = 'menu-command';

/** A failed host call, carrying the host's stable error code. */
export class HostError extends Error {
  readonly code: string;
  readonly details: unknown;

  constructor(info: ErrorInfo) {
    super(info.message);
    this.name = 'HostError';
    this.code = info.code;
    this.details = info.details;
  }
}

export interface HostApi extends BenchApi {
  readonly transportKind: HostTransport['kind'];
  /** The engine: one entry point for every command, events, sensor reports, key dispatch (M4 C4.1). */
  readonly engine: EngineApi;
  /** Documents to open at start (01 §1.1 rule 8), taken once. */
  startup(): Promise<Startup>;
  /** The engine stopped answering or answers again (reviews/M4-design-engine-restart.md). */
  onEngineStatus(
    handler: (status: { notResponding: boolean; generation: number }) => void,
  ): Promise<Unlisten>;
  /** Notices of the host itself (for example the agent server could not start; ruling O-6). */
  onHostNotice(handler: (notice: HostNotice) => void): Promise<Unlisten>;
  /** A native menu item's hint while it is highlighted (Open Recent's full path, 01 §3.3 line 190); `null` when the
   *  highlight moves elsewhere or the menu closes. */
  onMenuHint(handler: (text: string | null) => void): Promise<Unlisten>;
  /** A highlighted native menu item's description for the status bar's description segment (01 §9.1; M6 C6.1c item
   *  3: the command's label, a disabled item's reason after it); `null` when the highlight moves off or the menu
   *  closes. The kernel's `ui.statusBar.get` answers the same text. */
  onMenuDescription?(handler: (text: string | null) => void): Promise<Unlisten>;
  /** Restarts a stuck engine (the user's choice, never automatic). */
  restartEngine(): Promise<{ generation: number }>;
  ping(request: PingRequest): Promise<PingResponse>;
  appInfo(): Promise<EngineInfo>;
  onMenuCommand(handler: (event: MenuCommandEvent) => void): Promise<Unlisten>;
  /** M0 spikes (C0.2): reachable only when the host was started with --spike. */
  readonly spike: SpikeApi;
}

/** Refusal of every M0 diagnostic call in a build without them (C0.4; src/m0Diagnostics.d.ts). */
function notBuilt(): Promise<never> {
  return Promise.reject(
    new HostError({ code: 'diagnostics.notBuilt', message: 'this build contains no M0 diagnostics' }),
  );
}

/** The benchmark API of a build without M0 diagnostics: never a benchmark launch. */
const NO_BENCH: BenchApi = {
  benchPlan: () => Promise.resolve(null),
  benchReport: notBuilt,
  timingCheckPlan: () => Promise.resolve(null),
  timingReplay: notBuilt,
  timingCheckReset: notBuilt,
  timingCheckReport: notBuilt,
  timingSyncPrepare: notBuilt,
  timingSyncHeard: notBuilt,
  layoutCheckPlan: () => Promise.resolve(null),
  layoutCheckPut: notBuilt,
  layoutCheckGet: notBuilt,
  layoutCheckView: notBuilt,
};

/** The spike API of a build without M0 diagnostics: never a spike launch, every other call refused. */
const NO_SPIKES: SpikeApi = {
  mode: () => Promise.resolve(null),
  environment: notBuilt,
  nativeStart: notBuilt,
  nativeStop: notBuilt,
  simulatePen: notBuilt,
  probeNativeWindow: notBuilt,
  rawInputSink: notBuilt,
  saveLog: notBuilt,
  canvasScene: notBuilt,
  canvasPixels: notBuilt,
};

/**
 * Accepts a value delivered by a transport: JSON text (string or UTF-8 bytes) is parsed losslessly and validated;
 * anything else must pass `certify`. Returns undefined for anything invalid; never throws.
 */
export function acceptWire<T>(
  value: unknown,
  schema: Schema,
  check: (value: unknown) => value is T,
): T | undefined {
  try {
    if (typeof value === 'string') return certifyWireText<T>(value, schema, WIRE);
    if (value instanceof ArrayBuffer) {
      const text = decodeWireBytes(value);
      return text === undefined ? undefined : certifyWireText<T>(text, schema, WIRE);
    }
    return certify(check, value);
  } catch {
    return undefined;
  }
}

/** Normalises anything a transport rejects with into a `HostError`. */
export function toHostError(error: unknown): HostError {
  if (error instanceof HostError) return error;
  const info = acceptWire<ErrorInfo>(error, errorInfoSchema, isErrorInfo);
  if (info !== undefined) return new HostError(info);
  let message: string;
  try {
    message = error instanceof Error ? error.message : String(error);
  } catch {
    message = 'unreadable error value';
  }
  return new HostError({ code: 'internal', message });
}

async function call<T>(
  transport: HostTransport,
  command: string,
  args: unknown,
  schema: Schema,
  check: (value: unknown) => value is T,
): Promise<T> {
  let value: unknown;
  try {
    value = await transport.invoke(
      command,
      args === undefined ? undefined : { json: stringifyWireJson(args) },
    );
  } catch (error: unknown) {
    throw toHostError(error);
  }
  const data = acceptWire(value, schema, check);
  if (data === undefined) {
    throw new HostError({ code: 'ipc.invalidResponse', message: `unexpected response from ${command}` });
  }
  return data;
}

const STARTUP_SCHEMA: Schema = {
  type: 'object',
  properties: {
    open: { type: 'array', items: { type: 'string' } },
    canvas: {
      type: 'object',
      properties: {
        metrics: { type: 'boolean' },
        backend: { enum: ['webgpu', 'webgl2', null] },
        effectBytes: { type: ['integer', 'null'], minimum: 0 },
      },
      required: ['metrics', 'backend'],
      additionalProperties: false,
    },
  },
  required: ['open'],
  additionalProperties: false,
};

/** The host's startup answer: documents to open; the canvas's launch options (M4 C4.2b measurements). */
export interface Startup {
  open: string[];
  canvas?: { metrics: boolean; backend: 'webgpu' | 'webgl2' | null; effectBytes?: number | null };
}

/** A notice of the host: a message id with its help entry, the severity and the text. */
export interface HostNotice {
  messageId: string;
  severity: 'info' | 'warning' | 'error';
  text: string;
}

const HOST_NOTICE_SCHEMA: Schema = {
  type: 'object',
  properties: {
    messageId: { type: 'string', minLength: 1, maxLength: 128 },
    severity: { enum: ['info', 'warning', 'error'] },
    text: { type: 'string', maxLength: 4096 },
  },
  required: ['messageId', 'severity', 'text'],
  additionalProperties: false,
};

function isHostNotice(v: unknown): v is HostNotice {
  if (typeof v !== 'object' || v === null) return false;
  const o = v as Record<string, unknown>;
  return (
    typeof o['messageId'] === 'string' &&
    (o['severity'] === 'info' || o['severity'] === 'warning' || o['severity'] === 'error') &&
    typeof o['text'] === 'string'
  );
}

const MENU_HINT_SCHEMA: Schema = {
  type: 'object',
  properties: { text: { type: ['string', 'null'], maxLength: 4096 } },
  required: ['text'],
  additionalProperties: false,
};

function isMenuHint(v: unknown): v is { text: string | null } {
  if (typeof v !== 'object' || v === null) return false;
  const t = (v as Record<string, unknown>)['text'];
  return t === null || typeof t === 'string';
}

const ENGINE_STATUS_SCHEMA: Schema = {
  type: 'object',
  properties: { notResponding: { type: 'boolean' }, generation: { type: 'integer', minimum: 0 } },
  required: ['notResponding', 'generation'],
  additionalProperties: false,
};

function isEngineStatus(v: unknown): v is { notResponding: boolean; generation: number } {
  return (
    typeof v === 'object' &&
    v !== null &&
    typeof (v as { notResponding?: unknown }).notResponding === 'boolean'
  );
}

const GENERATION_SCHEMA: Schema = {
  type: 'object',
  properties: { generation: { type: 'integer', minimum: 0 } },
  required: ['generation'],
  additionalProperties: false,
};

function isGeneration(v: unknown): v is { generation: number } {
  return (
    typeof v === 'object' && v !== null && typeof (v as { generation?: unknown }).generation === 'number'
  );
}

function isStartup(v: unknown): v is Startup {
  return typeof v === 'object' && v !== null && Array.isArray((v as { open?: unknown }).open);
}

export function createHostApi(transport: HostTransport): HostApi {
  return {
    transportKind: transport.kind,
    engine: createEngineApi(transport),
    startup: () =>
      call(transport, 'startup', undefined, STARTUP_SCHEMA, isStartup).catch(() => ({
        open: [] as string[],
      })),
    onEngineStatus: (handler) =>
      transport.listen('engine-status', (payload) => {
        const v = acceptWire(payload, ENGINE_STATUS_SCHEMA, isEngineStatus);
        if (v !== undefined) handler(v);
      }),
    onHostNotice: (handler) =>
      transport.listen('host-notice', (payload) => {
        const v = acceptWire(payload, HOST_NOTICE_SCHEMA, isHostNotice);
        if (v !== undefined) handler(v);
      }),
    onMenuHint: (handler) =>
      transport.listen('menu-hint', (payload) => {
        const v = acceptWire(payload, MENU_HINT_SCHEMA, isMenuHint);
        if (v !== undefined) handler(v.text);
      }),
    // The same `{text: string | null}` form as a menu hint.
    onMenuDescription: (handler) =>
      transport.listen('menu-description', (payload) => {
        const v = acceptWire(payload, MENU_HINT_SCHEMA, isMenuHint);
        if (v !== undefined) handler(v.text);
      }),
    restartEngine: () => call(transport, 'restart_engine', undefined, GENERATION_SCHEMA, isGeneration),
    ping: (request) => call(transport, 'ping', request, pingResponseSchema, isPingResponse),
    appInfo: () => call(transport, 'app_info', undefined, engineInfoSchema, isEngineInfo),
    onMenuCommand: (handler) =>
      transport.listen(MENU_COMMAND_EVENT, (payload) => {
        // Malformed events are dropped: they can only come from a host/front-end version mismatch.
        const event = acceptWire(payload, menuCommandEventSchema, isMenuCommandEvent);
        if (event !== undefined) handler(event);
      }),
    // M0 diagnostics exist only in the diagnostics build. Their command names live in spikeApi.ts, which the default
    // bundle drops entirely, so it names none of them (C0.4).
    ...(__TT_M0_DIAGNOSTICS__ ? createBenchApi(transport) : NO_BENCH),
    spike: __TT_M0_DIAGNOSTICS__ ? createSpikeApi(transport) : NO_SPIKES,
  };
}
