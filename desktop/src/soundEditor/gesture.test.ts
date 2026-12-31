// The sound element editor's planner (07 §9.2, §9.3, §9.5; M8 design note 6 §3, §4): targets, clamps and commands.
import { describe, expect, it } from 'vitest';

import {
  ELEMENT,
  type GestureCommandId,
  elementDrag,
  elementTarget,
  envelopeAt,
  frameAt,
  frameLeft,
  framePx,
  levelY,
  sendPlanned,
  SOURCE,
  sourceDrag,
  sourceTarget,
  timeX,
} from './gesture';
import {
  parseEditorState,
  parsePlacements,
  propertiesLine,
  startRange,
  stopRange,
  type EditorPlacement,
} from './model';

const P = (
  id: string,
  startFrame: number,
  stopFrame: number,
  extra: Partial<EditorPlacement> = {},
): EditorPlacement => ({
  id,
  file: `${id}.wav`,
  assetId: `as_${id}`,
  startFrame,
  stopFrame,
  naturalEndFrame: stopFrame + 10,
  inPoint: 0,
  outPoint: 2.5,
  loops: 1,
  volume: 0,
  envelope: [],
  hasLipSync: false,
  missing: false,
  ...extra,
});
const LIST = [P('a', 1, 8), P('b', 12, 20)];
const AXIS = { zoom: 50, scroll: 0 };
const BAR_Y = ELEMENT.barTop + ELEMENT.barHeight / 2;

describe('the sound editor model', () => {
  it('parses the editor state and the placements, by start frame', () => {
    expect(parseEditorState({ open: false, elementId: null, dirty: false })?.open).toBe(false);
    const s = parseEditorState({
      open: true,
      elementId: 'el',
      selectedPlacementId: 'pl',
      currentFrame: 3,
      zoom: 60,
    });
    expect(s).toMatchObject({
      open: true,
      elementId: 'el',
      selectedPlacementId: 'pl',
      currentFrame: 3,
      zoom: 60,
    });
    const list = parsePlacements({
      placements: [
        { placementId: 'p2', startFrame: 9, stopFrame: 10, assetName: 'b.wav' },
        {
          placementId: 'p1',
          startFrame: 1,
          stopFrame: 8,
          naturalEndFrame: 60,
          assetName: 'line1.wav',
          envelope: [
            { time: 0, left: 0, right: 0 },
            { time: 0.5, left: 1 },
          ],
        },
      ],
    });
    expect(list?.map((p) => p.id)).toEqual(['p1', 'p2']);
    expect(list?.[0]?.envelope[1]).toEqual({ time: 0.5, left: 1, right: 1 });
    expect(list?.[1]?.naturalEndFrame).toBe(10);
  });

  it('bounds the frame fields by the neighbours and the natural end (07 §9.2)', () => {
    expect(startRange(LIST, 0)).toEqual({ min: 1, max: 4 });
    expect(stopRange(LIST, 0)).toEqual({ min: 1, max: 11 });
    expect(startRange(LIST, 1)).toEqual({ min: 9, max: Number.MAX_SAFE_INTEGER });
    expect(stopRange(LIST, 1)).toEqual({ min: 12, max: 30 });
  });
});

describe('the element panel', () => {
  it('takes the ruler, a bar’s handles and its body', () => {
    expect(framePx(50)).toBe(16);
    expect(frameAt(AXIS, 40)).toBe(3);
    expect(elementTarget(AXIS, LIST, 40, 5)).toEqual({ kind: 'ruler' });
    expect(elementTarget(AXIS, LIST, frameLeft(AXIS, 1) + 2, BAR_Y)).toEqual({ kind: 'start', index: 0 });
    expect(elementTarget(AXIS, LIST, frameLeft(AXIS, 9) - 2, BAR_Y)).toEqual({ kind: 'stop', index: 0 });
    expect(elementTarget(AXIS, LIST, 40, BAR_Y)).toEqual({ kind: 'body', index: 0 });
    expect(elementTarget(AXIS, LIST, frameLeft(AXIS, 10), BAR_Y)).toEqual({ kind: 'none' });
  });

  it('a click selects; a drag moves, stopping at the next placement; the stop handle trims to its bound', () => {
    const select = ['sound.editor.state.set', { selectedPlacementId: 'a' }];
    expect(elementDrag(AXIS, LIST, { kind: 'body', index: 0 }, 40, 41).commands).toEqual([select]);
    const moved = elementDrag(AXIS, LIST, { kind: 'body', index: 0 }, 40, 40 + 2 * 16);
    expect(moved.commands).toEqual([
      select,
      ['sound.placement.move', { placementId: 'a', startFrame: 3, onOverlap: 'clamp' }],
    ]);
    expect(moved.ghost).toEqual({ index: 0, from: 3, to: 10 });
    // Ten frames right: stops at 4 (8 frames long, the next starts at 12).
    expect(elementDrag(AXIS, LIST, { kind: 'start', index: 0 }, 40, 40 + 160).ghost).toEqual({
      index: 0,
      from: 4,
      to: 11,
    });
    // Left past frame 1: stays at 1.
    expect(elementDrag(AXIS, LIST, { kind: 'body', index: 0 }, 40, 0).ghost?.from).toBe(1);
    const trim = elementDrag(AXIS, LIST, { kind: 'stop', index: 0 }, 126, 126 + 10 * 16);
    expect(trim.commands[1]).toEqual(['sound.placement.trim', { placementId: 'a', stopFrame: 11 }]);
    expect(elementDrag(AXIS, LIST, { kind: 'ruler' }, 10, 72).commands).toEqual([
      ['sound.editor.state.set', { currentFrame: 5 }],
    ]);
  });
});

describe('the current-sound panel', () => {
  const A = { zoom: 50, scroll: 0, height: 118 };
  const env = P('a', 1, 8, {
    inPoint: 0.5,
    outPoint: 2,
    envelope: [
      { time: 0.5, left: 0, right: 0 },
      { time: 1, left: 1, right: 1 },
    ],
  });

  it('interpolates the envelope and holds it at the ends (07 §9.5)', () => {
    expect(envelopeAt([], 3)).toBe(1);
    expect(envelopeAt(env.envelope, 0.75)).toBeCloseTo(0.5);
    expect(envelopeAt(env.envelope, 0.1)).toBe(0);
    expect(envelopeAt(env.envelope, 5)).toBe(1);
  });

  it('takes a point, the handles, the line and the band', () => {
    expect(sourceTarget(A, env, timeX(A, 1), levelY(A, 1))).toEqual({ kind: 'point', index: 1 });
    expect(sourceTarget(A, env, timeX(A, 2) + 2, 80)).toEqual({ kind: 'out' });
    expect(sourceTarget(A, env, timeX(A, 1.5), levelY(A, 1) + 2)).toEqual({ kind: 'line' });
    expect(sourceTarget(A, env, timeX(A, 1.5), 100)).toEqual({ kind: 'band' });
    expect(sourceTarget(A, env, timeX(A, 3), 80)).toEqual({ kind: 'none' });
    // The seconds ruler carries the playback pointer (07 §9.3; C8.1b).
    expect(sourceTarget(A, env, 100, SOURCE.ruler - 1)).toEqual({ kind: 'pointer' });
  });

  it('trims, slides, adds, moves (between its neighbours, the level alone with the constrain key) and removes', () => {
    const at = (t: number, y = 80) => ({ x: timeX(A, t), y });
    expect(sourceDrag(A, env, { kind: 'in' }, at(0.5), at(3), false).commands).toEqual([
      ['sound.placement.set', { placementId: 'a', inPoint: 1.999 }],
    ]);
    expect(sourceDrag(A, env, { kind: 'band' }, at(1), at(0), false).commands).toEqual([
      ['sound.placement.set', { placementId: 'a', inPoint: 0, outPoint: 1.5 }],
    ]);
    const add = sourceDrag(A, env, { kind: 'line' }, at(1.5, levelY(A, 1)), at(1.5, levelY(A, 1)), false);
    expect(add.commands).toEqual([
      ['sound.envelope.point.add', { placementId: 'a', time: 1.5, left: 1, right: 1 }],
    ]);
    const moved = sourceDrag(
      A,
      env,
      { kind: 'point', index: 1 },
      at(1, levelY(A, 1)),
      at(0, levelY(A, 0.5)),
      false,
    );
    expect(moved.commands).toEqual([
      ['sound.envelope.point.move', { placementId: 'a', index: 1, time: 0.5, left: 0.5, right: 0.5 }],
    ]);
    const level = sourceDrag(
      A,
      env,
      { kind: 'point', index: 1 },
      at(1, levelY(A, 1)),
      at(0, levelY(A, 0.5)),
      true,
    );
    expect(level.commands).toEqual([
      ['sound.envelope.point.move', { placementId: 'a', index: 1, left: 0.5, right: 0.5 }],
    ]);
    const gone = sourceDrag(
      A,
      env,
      { kind: 'point', index: 0 },
      at(0.5, levelY(A, 0)),
      at(0.5, A.height + 30),
      false,
    );
    expect(gone.commands).toEqual([['sound.envelope.point.remove', { placementId: 'a', index: 0 }]]);
  });

  it('sets the playback pointer within the kept range, at a click or along a drag', () => {
    const at = (x: number) => sourceDrag(A, env, { kind: 'pointer' }, { x: 0, y: 5 }, { x, y: 5 }, false);
    expect(at(timeX(A, 1.25)).commands).toEqual([['sound.editor.state.set', { pointer: 1.25 }]]);
    expect(at(timeX(A, 1.25)).ghost?.pointer).toBe(1.25);
    // Before the in-point and past the out-point: the kept range's ends.
    expect(at(timeX(A, 0.2)).commands).toEqual([['sound.editor.state.set', { pointer: env.inPoint }]]);
    expect(at(timeX(A, 9)).commands).toEqual([['sound.editor.state.set', { pointer: env.outPoint }]]);
  });
});

describe('sendPlanned', () => {
  it('sends each planned command under its own id with its own parameters', async () => {
    const ids: GestureCommandId[] = [
      'sound.editor.state.set',
      'sound.placement.move',
      'sound.placement.trim',
      'sound.placement.set',
      'sound.envelope.point.add',
      'sound.envelope.point.move',
      'sound.envelope.point.remove',
    ];
    const sent: [string, Record<string, unknown>][] = [];
    for (const id of ids)
      await sendPlanned(
        (c, p) => {
          sent.push([c, p]);
          return Promise.resolve(null);
        },
        [id, { n: id.length }],
      );
    expect(sent).toEqual(ids.map((id) => [id, { n: id.length }]));
  });
});

describe("a sound's properties line (07 §2.4)", () => {
  it('names the layout, the bit depth, kHz and seconds with 3 decimals, leaving out what is not known', () => {
    expect(propertiesLine({ channels: 1, bitDepth: 24, sampleRate: 48000, duration: 61.25 })).toBe(
      'Mono, 24-bit, 48.000 kHz, 61.250 s',
    );
    // An MP3 has no bit depth.
    expect(propertiesLine({ channels: 2, bitDepth: null, sampleRate: 22050, duration: 0.0004 })).toBe(
      'Stereo, 22.050 kHz, 0.000 s',
    );
    expect(propertiesLine({ channels: 6, bitDepth: 16, sampleRate: 96000, duration: 1 })).toBe(
      '6 channels, 16-bit, 96.000 kHz, 1.000 s',
    );
    expect(propertiesLine({ channels: null, bitDepth: null, sampleRate: null, duration: null })).toBe('');
  });
});
