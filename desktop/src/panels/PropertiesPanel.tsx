// The Properties panel (01 §5.2 `properties`; M4 C4.4a): pages for the active tool's options, the current pen (the Pen
// panel's content, 02 §6.1), the drawing inspector (02 §9) and the current element's panel (04 §6.1, §6.3; M5 C5.2b). Choosing a page changes nothing but what the panel shows (`navigate`).
import { useEffect, useState } from 'react';

import { CellsPage } from './CellsPage';
import { DrawingInspectorPage } from './DrawingInspectorPage';
import { ElementPage } from './ElementPage';
import { MotionPointPage } from './MotionPointPage';
import { PenPanel } from './PenPanel';
import { PROPERTIES_PAGE_EVENT } from './propertiesPage';
import { ToolOptionsPage } from './ToolOptionsPage';
import { useShell } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';

const PAGES = [
  { id: 'toolOptions', label: 'Tool options' },
  { id: 'pen', label: 'Pen' },
  { id: 'drawing', label: 'Drawing' },
  { id: 'element', label: 'Element' },
  { id: 'cells', label: 'Cells' },
  { id: 'motionPoint', label: 'Motion point' },
] as const;

type Page = (typeof PAGES)[number]['id'];

export function PropertiesPanel() {
  useRenderProbe('PropertiesPanel');
  const { engine } = useShell();
  const [page, setPage] = useState<Page>('toolOptions');
  // A person's own act may bring its page forward (F-101 item 2, G-47 item 10), also one in another window.
  useEffect(() => {
    const show = (want: unknown) => {
      if (PAGES.some((p) => p.id === want)) setPage(want as Page);
    };
    const on = (e: Event) => {
      show(e instanceof CustomEvent ? (e.detail as unknown) : null);
    };
    window.addEventListener(PROPERTIES_PAGE_EVENT, on);
    let stopped = false;
    let off: (() => void) | null = null;
    void engine
      .onPropertiesPage?.(show)
      .then((u) => {
        if (stopped) u();
        else off = u;
      })
      .catch(() => undefined);
    return () => {
      stopped = true;
      off?.();
      window.removeEventListener(PROPERTIES_PAGE_EVENT, on);
    };
  }, [engine]);
  return (
    <div className="properties-panel" data-tt-role="panel" data-tt-id="properties" data-tt-label="Properties">
      <div className="tabs" role="tablist" aria-label="Properties pages">
        {PAGES.map((p) => (
          <button
            key={p.id}
            type="button"
            role="tab"
            aria-selected={page === p.id}
            data-tt-role="tab"
            data-tt-id={`properties.page.${p.id}`}
            data-tt-gui-only="navigate"
            onClick={() => {
              setPage(p.id);
            }}
          >
            {p.label}
          </button>
        ))}
      </div>
      <div role="tabpanel">
        {page === 'toolOptions' ? (
          <ToolOptionsPage />
        ) : page === 'pen' ? (
          <PenPanel />
        ) : page === 'drawing' ? (
          <DrawingInspectorPage />
        ) : page === 'element' ? (
          <ElementPage />
        ) : page === 'motionPoint' ? (
          <MotionPointPage />
        ) : (
          <CellsPage idPrefix="properties.cells" />
        )}
      </div>
    </div>
  );
}
