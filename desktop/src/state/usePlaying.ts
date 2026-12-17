// Whether playback runs, for a page that reads nothing for a played frame and once when playback stops (E-84 item 3;
// rulings F-45 item 7 and F-53 item 2): `null` until the kernel has said so, then kept by the playback notices.
import { useEffect, useRef, useState } from 'react';

import type { EngineApi } from '../ipc';
import { useReadGate } from './readGate';

const obj = (v: unknown): Record<string, unknown> =>
  typeof v === 'object' && v !== null ? (v as Record<string, unknown>) : {};

export function usePlaying(engine: EngineApi): boolean | null {
  const [playing, setPlaying] = useState<boolean | null>(null);
  const gate = useReadGate();
  const reader = useRef<() => void>(() => undefined);
  useEffect(() => {
    reader.current = () => {
      const live = gate();
      void engine
        .run('playback.state.get', {})
        .done.then((env) => {
          if (live() && env.status === 'ok') setPlaying(obj(env.result)['playing'] === true);
        })
        .catch(() => undefined);
    };
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    reader.current();
    void engine
      .onEvent((e) => {
        if (
          e.name === 'playback.started' ||
          (e.name === 'timeline.currentFrame.changed' && obj(e.payload)['source'] === 'playback')
        )
          setPlaying(true);
        else if (e.name === 'playback.stopped') setPlaying(false);
        // A state asked for in the project before is dropped with it.
        else if (e.name === 'project.opened') reader.current();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2).
        reader.current();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);
  return playing;
}
