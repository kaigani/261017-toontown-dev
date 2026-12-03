// @vitest-environment node
// Ruling F-45 item 6 (R15, docs/canvas-format.md): a structurally valid scene answer over a ceiling is refused whole,
// before anything is built from the list: a polyline over 10,000 points, more than 100,000 markers, more than 100,000
// entries in a per-element list. At the ceiling it is accepted.
import { describe, expect, it } from 'vitest';

import { CEILINGS, segmentsOf, stagingOf } from './sceneStaging';

const empty = () => ({
  paths: [] as unknown[],
  markers: [] as unknown[],
  pivotPaths: [] as unknown[],
  ghosts: [] as unknown[],
  arms: [] as unknown[],
  nudge: null,
  furniture: null,
  thinned: false,
  capped: false,
});

const line = (n: number) => Array.from({ length: n }, (_, i) => [i, 0]);

describe('the scene answer ceilings (R15)', () => {
  it('a path of 10,000 points is read; one of 10,001 is refused', () => {
    const at = (n: number) => ({
      ...empty(),
      paths: [{ nodeId: 'el_1', points: line(n), motionPoints: [], current: null }],
    });
    expect(stagingOf(at(CEILINGS.pointsPerPolyline)).paths[0]?.points).toHaveLength(10_000);
    expect(() => stagingOf(at(CEILINGS.pointsPerPolyline + 1))).toThrow(
      'staging/paths/0/points: 10001 items, over the ceiling of 10000',
    );
  });

  it('a ghost or a pivot path over the polyline ceiling is refused', () => {
    const ghost = { ...empty(), ghosts: [{ elementId: 'el_1', pegId: 'el_2', points: line(10_001) }] };
    expect(() => stagingOf(ghost)).toThrow('staging/ghosts/0/points: 10001 items');
    const pivot = { ...empty(), pivotPaths: [{ nodeId: 'el_1', points: line(10_001) }] };
    expect(() => stagingOf(pivot)).toThrow('staging/pivotPaths/0/points: 10001 items');
  });

  it('more than 100,000 markers, or segments, are refused before any entry is read', () => {
    // The entries are not even records: the length is checked first.
    const many = Array.from({ length: CEILINGS.markers + 1 }, () => null);
    expect(() => stagingOf({ ...empty(), markers: many })).toThrow(
      'staging/markers: 100001 items, over the ceiling of 100000',
    );
    expect(() => segmentsOf(many)).toThrow('segments: 100001 items, over the ceiling of 100000');
  });
});
