// C81B-R1L-01 (M8 ruling H-25): a press in the Timeline left the Camera view as the kernel's focused panel, so Delete
// on a selected sound clip ran in the staging context and deleted the clip's element. The window reports the panel a
// press lands in (`pressedPanel`); the kernel makes it the focused panel (`c81b_r1_fixes`). A press elsewhere is not
// reported, so the focus stays where the person last acted (01 §6.4; ruling F-108 item 2).
import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import type { EngineApi, ShellReport } from '../ipc';
import type { ShellServices } from '../state/context';
import { pressedPanelOf, usePressedPanelReport } from './actedSurface';

afterEach(() => {
  cleanup();
});

function Panels({ services }: { services: ShellServices }) {
  usePressedPanelReport(services);
  return (
    <div>
      <div className="timeline-panel">
        <canvas data-tt-id="timeline-tracks" />
      </div>
      <div className="xsheet-panel">
        <div data-tt-id="sheet-cell" />
      </div>
      <div className="function-editor">
        <canvas data-tt-id="plot" />
      </div>
      <div className="view-panel" data-tt-id="cameraView">
        <div data-tt-role="canvas" data-tt-id="cameraView.canvas" />
      </div>
      <div className="properties-panel" data-tt-id="properties">
        <input data-tt-id="field" />
      </div>
    </div>
  );
}

function reporting(): { services: ShellServices; reports: ShellReport[] } {
  const reports: ShellReport[] = [];
  const engine = {
    report: (r: ShellReport) => {
      reports.push(r);
      return Promise.resolve();
    },
  } as unknown as EngineApi;
  return { services: { engine } as unknown as ShellServices, reports };
}

const at = (id: string) => document.querySelector(`[data-tt-id="${id}"]`);

describe('the pressed panel (C81B-R1L-01)', () => {
  it('reports a press in the Timeline, the sheet, the function editor and a view by its panel id', () => {
    const { services, reports } = reporting();
    render(<Panels services={services} />);
    for (const [id, panel] of [
      ['timeline-tracks', 'timeline'],
      ['sheet-cell', 'xsheet'],
      ['plot', 'functionEditor'],
      ['cameraView.canvas', 'cameraView'],
    ] as const) {
      const el = at(id);
      if (!el) throw new Error(id);
      fireEvent.pointerDown(el);
      expect(reports[reports.length - 1]).toEqual({ pressedPanel: panel });
    }
  });

  it('reports every press, the same panel again too, and none outside the panels', () => {
    const { services, reports } = reporting();
    render(<Panels services={services} />);
    const tracks = at('timeline-tracks');
    const field = at('field');
    if (!tracks || !field) throw new Error('fixture');
    fireEvent.pointerDown(tracks);
    fireEvent.pointerDown(tracks);
    expect(reports).toEqual([{ pressedPanel: 'timeline' }, { pressedPanel: 'timeline' }]);
    fireEvent.pointerDown(field);
    expect(reports).toHaveLength(2);
    expect(pressedPanelOf(null)).toBeNull();
  });
});
