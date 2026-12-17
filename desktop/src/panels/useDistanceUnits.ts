// The display unit of distances for the panels that show them (05 line 840: "Units follow the coordinate-unit preference
// (distances)"; ruling F-99 item 6): the function editor's Value for a path projection, the motion point page's position
// and pivots, the camera page's offsets. One conversion, `transformModel.ts`'s, for display and for typing, as the
// transform fields use it; read from `staging.units.*` and again when a preference changes.
import { useCallback, useEffect, useRef, useState } from 'react';

import type { NumericRange } from '../shell/numeric';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import {
  formatDistance,
  parseDistance,
  UNIT_FACTOR,
  UNIT_LABEL,
  unitOf,
  type Axis,
  type Unit,
} from './transformModel';

const UNIT_PREFS = ['staging.units.coordinate', 'staging.units.showSuffix'];

export interface DistanceUnits {
  readonly unit: Unit;
  readonly suffix: boolean;
}

export const DEFAULT_UNITS: DistanceUnits = { unit: 'fields', suffix: true };

const obj = (v: unknown): Record<string, unknown> =>
  typeof v === 'object' && v !== null ? (v as Record<string, unknown>) : {};

/** The staging distance units, read at mount and on each `prefs.changed` that names one of them. */
export function useDistanceUnits(): DistanceUnits {
  const { engine } = useShell();
  const gate = useReadGate('window');
  const [units, setUnits] = useState<DistanceUnits>(DEFAULT_UNITS);
  const read = useCallback(() => {
    const live = gate();
    void engine
      .run('prefs.get', { keys: UNIT_PREFS })
      .done.then((env) => {
        if (!live() || env.status !== 'ok') return;
        const values = obj(obj(env.result)['values']);
        setUnits({
          unit: unitOf(values['staging.units.coordinate']),
          suffix: values['staging.units.showSuffix'] !== false,
        });
      })
      .catch(() => undefined);
  }, [engine, gate]);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    read();
    void engine
      .onEvent((e) => {
        if (e.name !== 'prefs.changed') return;
        const keys = obj(e.payload)['keys'];
        if (!Array.isArray(keys) || keys.some((k) => UNIT_PREFS.includes(String(k)))) reader.current();
      })
      .then((u) => {
        if (stopped) u();
        else {
          off = u;
          reader.current();
        }
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, read]);
  return units;
}

/** A distance field's conversion: the value shown (display units) from the kernel's (fields), the typed value back,
 *  and the field's format, parse and unit label. */
export function distanceField(units: DistanceUnits, axis: Axis) {
  const factor = UNIT_FACTOR[units.unit];
  return {
    shown: (fields: number) => fields * factor,
    stored: (display: number) => display / factor,
    format: (display: number) => formatDistance(display, axis, units.suffix),
    parse: (text: string, range: NumericRange) => parseDistance(text, range, axis),
    unit: UNIT_LABEL[units.unit],
  };
}
