// The sound element editor's model (07 §9; M8 design note 6): the kernel's editor state (`sound.editor.state.get`)
// and the element's placements (`sound.placement.list {elementId}`, which reads the editor's working copy while it is
// open, design note 2 §4), parsed for the panel. Pure.

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v);
const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const str = (v: unknown): v is string => typeof v === 'string';

/** `sound.editor.state.get`. */
export interface EditorState {
  readonly open: boolean;
  readonly elementId: string | null;
  readonly selectedPlacementId: string | null;
  readonly currentFrame: number;
  /** 0-100 (07 §9.4). */
  readonly zoom: number;
  readonly scrubbing: boolean;
  readonly loop: boolean;
  readonly dirty: boolean;
  /** The current-sound panel's playback pointer, source seconds (null: no placement selected; 07 §9.3). */
  readonly pointer: number | null;
  /** The frame the current-sound transport plays from: the pointer's frame in the placement's first loop. */
  readonly pointerFrame: number | null;
  /** What the editor's transports play now (null: nothing of this element). */
  readonly playing: EditorPlaying | null;
}

/** The editor's one-shot (`sound.editor.state.get`'s `playing`). */
export interface EditorPlaying {
  readonly playbackId: string;
  /** The element transport (the element's mix) or the current-sound transport (one placement). */
  readonly kind: 'element' | 'placement';
  /** The scene frame sounding (null within the device's lead or past the end). */
  readonly frame: number | null;
  /** The selected placement's source time sounding (null when it is not sounding). */
  readonly time: number | null;
}

function playing(v: unknown): EditorPlaying | null {
  if (!isObj(v) || !str(v['playbackId'])) return null;
  const kind = v['kind'];
  if (kind !== 'element' && kind !== 'placement') return null;
  return {
    playbackId: v['playbackId'],
    kind,
    frame: num(v['frame']) ? v['frame'] : null,
    time: num(v['time']) ? v['time'] : null,
  };
}

export function parseEditorState(v: unknown): EditorState | null {
  if (!isObj(v) || typeof v['open'] !== 'boolean') return null;
  return {
    open: v['open'],
    elementId: str(v['elementId']) ? v['elementId'] : null,
    selectedPlacementId: str(v['selectedPlacementId']) ? v['selectedPlacementId'] : null,
    currentFrame: num(v['currentFrame']) ? v['currentFrame'] : 1,
    zoom: num(v['zoom']) ? v['zoom'] : 50,
    scrubbing: v['scrubbing'] === true,
    loop: v['loop'] === true,
    dirty: v['dirty'] === true,
    pointer: num(v['pointer']) ? v['pointer'] : null,
    pointerFrame: num(v['pointerFrame']) ? v['pointerFrame'] : null,
    playing: playing(v['playing']),
  };
}

/** An envelope point (07 §9.5): source time in seconds, linear levels 0..1. */
export interface EnvelopePoint {
  readonly time: number;
  readonly left: number;
  readonly right: number;
}

/** One placement as the editor shows it. */
export interface EditorPlacement {
  readonly id: string;
  readonly file: string;
  /** Its sound asset (the current-sound panel's waveform and duration, 07 §9.3). */
  readonly assetId: string;
  readonly startFrame: number;
  readonly stopFrame: number;
  /** The last frame the kept segment and its loops cover (07 §1.2): the stop frame's upper bound. */
  readonly naturalEndFrame: number;
  readonly inPoint: number;
  readonly outPoint: number;
  readonly loops: number;
  /** −50..50 (07 §9.5, D2). */
  readonly volume: number;
  readonly envelope: readonly EnvelopePoint[];
  readonly hasLipSync: boolean;
  /** The asset is missing (07 §9.8): no waveform, no playback. */
  readonly missing: boolean;
}

function point(v: unknown): EnvelopePoint | null {
  if (!isObj(v) || !num(v['time']) || !num(v['left'])) return null;
  return { time: v['time'], left: v['left'], right: num(v['right']) ? v['right'] : v['left'] };
}

function placement(v: unknown): EditorPlacement | null {
  if (!isObj(v) || !str(v['placementId']) || !num(v['startFrame']) || !num(v['stopFrame'])) return null;
  const env = Array.isArray(v['envelope']) ? v['envelope'] : [];
  return {
    id: v['placementId'],
    file: str(v['assetName']) ? v['assetName'] : '',
    assetId: str(v['assetId']) ? v['assetId'] : '',
    startFrame: v['startFrame'],
    stopFrame: v['stopFrame'],
    naturalEndFrame: num(v['naturalEndFrame']) ? v['naturalEndFrame'] : v['stopFrame'],
    inPoint: num(v['inPoint']) ? v['inPoint'] : 0,
    outPoint: num(v['outPoint']) ? v['outPoint'] : 0,
    loops: num(v['loops']) ? v['loops'] : 1,
    volume: num(v['volume']) ? v['volume'] : 0,
    envelope: env.map(point).filter((p): p is EnvelopePoint => p !== null),
    hasLipSync: v['hasLipSync'] === true,
    missing: v['missing'] === true,
  };
}

/** `sound.placement.list {elementId}`'s streamed flag. */
export function parseStreamed(v: unknown): boolean {
  return isObj(v) && v['streamed'] === true;
}

/** `sound.placement.list`'s placements, by start frame. */
export function parsePlacements(v: unknown): EditorPlacement[] | null {
  if (!isObj(v) || !Array.isArray(v['placements'])) return null;
  return v['placements']
    .map(placement)
    .filter((p): p is EditorPlacement => p !== null)
    .sort((a, b) => a.startFrame - b.startFrame);
}

/** The frames a start-frame field accepts for placement `i` (07 §9.2: 1 … next start − length). */
export function startRange(list: readonly EditorPlacement[], i: number): { min: number; max: number } | null {
  const p = list[i];
  if (!p) return null;
  const length = p.stopFrame - p.startFrame + 1;
  const prev = list[i - 1];
  const next = list[i + 1];
  const min = prev ? prev.stopFrame + 1 : 1;
  const max = next ? next.startFrame - length : Number.MAX_SAFE_INTEGER;
  return { min, max: Math.max(min, max) };
}

/** The frames a stop-frame field accepts (07 §9.2: start … min(natural end, next start − 1)). */
export function stopRange(list: readonly EditorPlacement[], i: number): { min: number; max: number } | null {
  const p = list[i];
  if (!p) return null;
  const next = list[i + 1];
  const max = Math.min(p.naturalEndFrame, next ? next.startFrame - 1 : Number.MAX_SAFE_INTEGER);
  return { min: p.startFrame, max: Math.max(p.startFrame, max) };
}

/** What the panel shows of the editor, as one text: its canvases carry it as their value, so a client (an agent, the
 *  diagnostics check) can wait for the panel to show the state it reads from the kernel (a wait for a state, D-45). */
export function shownKey(state: EditorState | null, placements: readonly EditorPlacement[]): string {
  if (!state?.open) return 'closed';
  return JSON.stringify({
    zoom: state.zoom,
    currentFrame: state.currentFrame,
    selected: state.selectedPlacementId,
    placements: placements.map((p) => [
      p.id,
      p.startFrame,
      p.stopFrame,
      p.inPoint,
      p.outPoint,
      p.envelope.map((e) => [e.time, e.left, e.right]),
    ]),
  });
}

/** 07 §2.4's one-line summary of a sound: the channel layout (Mono / Stereo), the bit depth, the sample rate in kHz
 *  with 3 decimals and the duration in seconds with 3 decimals; a member the file does not have (an MP3's bit depth)
 *  or not yet known is left out. Empty when nothing is known. */
export function propertiesLine(f: {
  readonly channels: number | null;
  readonly bitDepth: number | null;
  readonly sampleRate: number | null;
  readonly duration: number | null;
}): string {
  const parts: string[] = [];
  if (f.channels !== null)
    parts.push(f.channels === 1 ? 'Mono' : f.channels === 2 ? 'Stereo' : `${String(f.channels)} channels`);
  if (f.bitDepth !== null) parts.push(`${String(f.bitDepth)}-bit`);
  if (f.sampleRate !== null) parts.push(`${(f.sampleRate / 1000).toFixed(3)} kHz`);
  if (f.duration !== null) parts.push(`${f.duration.toFixed(3)} s`);
  return parts.join(', ');
}
