// M0 spike API (C0.2 tablet input, C0.3 canvas throughput). Same boundary as the product API: every value from the host, including each
// streamed channel message, is certified against its schema before UI code sees it. Not product API.
import { certifyPixelFrame, certifyRenderList } from './binaryEnvelope';
import { HostError, toHostError } from './hostApi';
import { certify } from './schema';
import {
  isNativeBatch,
  isNativeStartInfo,
  isPenSimReport,
  isProbeResult,
  isSavedLog,
  isSpikeEnvironment,
  isSpikeModeOrNull,
} from './spikeSchemas';
import type { HostTransport } from './transport';
import type {
  CanvasSceneRequest,
  NativeBatch,
  NativeStartInfo,
  PenSimReport,
  PenSimRequest,
  PixelFramePayload,
  ProbeResult,
  RenderListPayload,
  SavedLog,
  SpikeEnvironment,
  SpikeMode,
  BenchPlan,
} from './types';
import { isBenchPlanOrNull, isNull, isTimingCheckPlanOrNull } from './wireSchemas';

/** M0 diagnostics: the IPC benchmark (`--ipc-bench`). Only the diagnostics build calls the host (C0.4). */
export interface BenchApi {
  /** The benchmark requested on the command line, or null. */
  benchPlan(): Promise<BenchPlan | null>;
  /** Hands the measurements to the host, which writes them and exits. */
  benchReport(report: unknown): Promise<void>;
  /** M5 C5.1b: the Timeline's three-way check requested on the command line (`--timing-check`), or null. */
  timingCheckPlan(): Promise<TimingCheckPlan | null>;
  /** The kernel interpreter's plan for a layout and samples, nothing committed (`timing_replay`). */
  timingReplay(request: { layout: unknown; samples: unknown }): Promise<unknown>;
  /** Opens the check's sample document again, its changes discarded. */
  timingCheckReset(): Promise<void>;
  /** Hands the check's report to the host, which writes it and exits. */
  timingCheckReport(report: unknown): Promise<void>;
  /** M8 C8.1b, the sync receipt: writes its click track into `dir` and answers the file's path. */
  timingSyncPrepare(dir: string): Promise<string>;
  /** What the audio output reports now, with the host's clock (nanoseconds since the first read). */
  timingSyncHeard(): Promise<SyncHeard>;
  /** M7 C7.1b: the colour surfaces' layout check requested on the command line (`--layout-check`), or null. */
  layoutCheckPlan(): Promise<{ image: string | null; dir?: string | null } | null>;
  /** The colour editor window's answer, left for the main window (`put`) and read by it (`get`). */
  layoutCheckPut(answer: unknown): Promise<void>;
  layoutCheckGet(): Promise<unknown>;
  /** The main window's size (logical pixels) and zoom; the editor's window at its least size. */
  layoutCheckView(view: { zoom?: number; editor?: 'least'; size?: readonly [number, number] }): Promise<void>;
}

/** What the audio output reports at one instant (`ExecutorHandle::sound_heard`), with the host's clock. */
export interface SyncHeard {
  atNs: number;
  heard: {
    open: boolean;
    position: number;
    lead: number;
    mixSample: number | null;
    run: boolean;
    underruns: number;
    /** Stream frame of the playing program's time 0 (a run's or a one-shot's start), or null. */
    programStart: number | null;
    /** Stream frame where the last scrub slice begins, or null. */
    sliceStart: number | null;
  } | null;
}

/** The three-way check's plan: the gestures are made by real input from outside (`external`), or by the window. */
export interface TimingCheckPlan {
  external: boolean;
  /** Only the cases whose name contains this text (a probe's subset), or null. */
  only: string | null;
  /** The window's budgets (plan §6.2) instead of the three-way rows. */
  budgets: boolean;
  /** The report's folder (the budgets save their scene there while building it), or null. */
  workDir: string | null;
}

export interface SpikeApi {
  /** The spike launch (`--spike tablet`), or null in a normal launch. */
  mode(): Promise<SpikeMode | null>;
  /** Host facts for the log: OS build, webview runtime version, CPU count, window geometry. */
  environment(): Promise<SpikeEnvironment>;
  /** Starts the native listener; `onBatch` receives validated batches, `onInvalid` counts rejected messages. */
  nativeStart(onBatch: (batch: NativeBatch) => void, onInvalid?: () => void): Promise<NativeStartInfo>;
  nativeStop(): Promise<void>;
  /** Windows only: injects a synthetic pen stroke into the app's own window. */
  simulatePen(request: PenSimRequest): Promise<PenSimReport>;
  /**
   * Windows only: the same stroke into a plain same-process native window with WM_POINTER and raw-input listeners,
   * plus a RealTimeStylus unless `rts` is false (C02-R1-04).
   */
  probeNativeWindow(request: PenSimRequest, rts?: boolean): Promise<ProbeResult>;
  /** Windows only: starts (`true`) or stops (`false`, returns its counts) the raw-input HID listener. */
  rawInputSink(start: boolean): Promise<ProbeResult>;
  /** Writes the log to the `--spike-log` path. */
  saveLog(log: unknown): Promise<SavedLog>;
  /** C0.3: one binary render list (`tauri::ipc::Response`), its envelope certified. */
  canvasScene(request: CanvasSceneRequest): Promise<RenderListPayload>;
  /** C0.3: a synthetic RGBA8 frame of `width × height` (host-raster fallback estimate), its envelope certified. */
  canvasPixels(width: number, height: number, frame: number): Promise<PixelFramePayload>;
}

async function binary(
  transport: HostTransport,
  command: string,
  args: Record<string, unknown>,
): Promise<ArrayBuffer> {
  if (!transport.invokeBinary) {
    throw new HostError({ code: 'ipc.unsupported', message: 'transport has no binary responses' });
  }
  try {
    return await transport.invokeBinary(command, args);
  } catch (error: unknown) {
    throw toHostError(error);
  }
}

async function checked<T>(
  promise: Promise<unknown>,
  command: string,
  check: (v: unknown) => v is T,
): Promise<T> {
  let value: unknown;
  try {
    value = await promise;
  } catch (error: unknown) {
    throw toHostError(error);
  }
  const data = certify(check, value);
  if (data === undefined) {
    throw new HostError({ code: 'ipc.invalidResponse', message: `unexpected response from ${command}` });
  }
  return data;
}

export function createBenchApi(transport: HostTransport): BenchApi {
  return {
    benchPlan: () => checked(transport.invoke('bench_plan'), 'bench_plan', isBenchPlanOrNull),
    benchReport: async (report) => {
      await checked(transport.invoke('bench_report', { report }), 'bench_report', isNull);
    },
    timingCheckPlan: () =>
      checked(transport.invoke('timing_check_plan'), 'timing_check_plan', isTimingCheckPlanOrNull),
    timingReplay: (request) =>
      checked(
        transport.invoke('timing_replay', { json: JSON.stringify(request) }),
        'timing_replay',
        (v: unknown): v is unknown => v !== undefined,
      ),
    timingCheckReset: async () => {
      await checked(transport.invoke('timing_check_reset'), 'timing_check_reset', isNull);
    },
    timingCheckReport: async (report) => {
      await checked(transport.invoke('timing_check_report', { report }), 'timing_check_report', isNull);
    },
    timingSyncPrepare: async (dir) => {
      const v = await checked(
        transport.invoke('timing_sync', { op: 'prepare', dir }),
        'timing_sync',
        (x: unknown): x is { path: string } =>
          typeof x === 'object' && x !== null && typeof (x as { path?: unknown }).path === 'string',
      );
      return v.path;
    },
    timingSyncHeard: () =>
      checked(
        transport.invoke('timing_sync', { op: 'heard' }),
        'timing_sync',
        (x: unknown): x is SyncHeard =>
          typeof x === 'object' && x !== null && typeof (x as { atNs?: unknown }).atNs === 'number',
      ),
    layoutCheckPlan: () =>
      checked(
        transport.invoke('layout_check_plan'),
        'layout_check_plan',
        (v: unknown): v is { image: string | null; dir?: string | null } | null =>
          v === null ||
          (typeof v === 'object' && 'image' in v && (v.image === null || typeof v.image === 'string')),
      ),
    layoutCheckPut: async (answer) => {
      await checked(transport.invoke('layout_check_put', { answer }), 'layout_check_put', isNull);
    },
    layoutCheckGet: () =>
      checked(
        transport.invoke('layout_check_get'),
        'layout_check_get',
        (v: unknown): v is unknown => v !== undefined,
      ),
    layoutCheckView: async (view) => {
      await checked(transport.invoke('layout_check_view', { ...view }), 'layout_check_view', isNull);
    },
  };
}

export function createSpikeApi(transport: HostTransport): SpikeApi {
  return {
    mode: () => checked(transport.invoke('spike_mode'), 'spike_mode', isSpikeModeOrNull),
    environment: () =>
      checked(transport.invoke('spike_environment'), 'spike_environment', isSpikeEnvironment),
    nativeStart: (onBatch, onInvalid) => {
      if (!transport.invokeWithChannel) {
        return Promise.reject(
          new HostError({ code: 'ipc.unsupported', message: 'transport has no channels' }),
        );
      }
      return checked(
        transport.invokeWithChannel('spike_tablet_native_start', {}, 'channel', (message) => {
          const batch = certify(isNativeBatch, message);
          if (batch) onBatch(batch);
          else onInvalid?.();
        }),
        'spike_tablet_native_start',
        isNativeStartInfo,
      );
    },
    nativeStop: async () => {
      await checked(transport.invoke('spike_tablet_native_stop'), 'spike_tablet_native_stop', isNull);
    },
    simulatePen: (request) =>
      checked(transport.invoke('spike_pen_simulate', { request }), 'spike_pen_simulate', isPenSimReport),
    probeNativeWindow: (request, rts = true) =>
      checked(
        transport.invoke('spike_probe_native_window', { request, rts }),
        'spike_probe_native_window',
        isProbeResult,
      ),
    rawInputSink: (start) =>
      checked(transport.invoke('spike_raw_input_sink', { start }), 'spike_raw_input_sink', isProbeResult),
    saveLog: (log) => checked(transport.invoke('spike_save_log', { log }), 'spike_save_log', isSavedLog),
    canvasScene: async (request) => {
      const bytes = await binary(transport, 'spike_canvas_scene', { request });
      return { header: certifyRenderList(bytes), bytes };
    },
    canvasPixels: async (width, height, frame) => {
      const bytes = await binary(transport, 'spike_canvas_pixels', { width, height, frame });
      return { header: certifyPixelFrame(bytes), bytes };
    },
  };
}
