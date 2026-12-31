// The way from an effect's page to its exact picture (06 §5.2): the Effect preview panel, opened or brought forward.
// The Window menu shows and hides the panel as it does every other (01 §5.2).
import { useMemo } from 'react';

import { useActions } from '../shell/actionsApi';
import { enabledIn, useAvailability } from '../shell/useAvailability';

const OPEN = 'fx.preview.open';

export function OpenPreview() {
  const actions = useActions();
  const refs = useMemo(() => [{ commandId: OPEN, params: {} }], []);
  const can = useAvailability(refs)({ commandId: OPEN, params: {} });
  return (
    <p className="open-preview">
      <button
        type="button"
        disabled={!enabledIn(can)}
        title={can?.reason ?? 'Show the panel that renders frames as an export writes them (fx.preview.open)'}
        data-tt-role="button"
        data-tt-id="properties.effect.openPreview"
        data-tt-command={OPEN}
        data-tt-params="{}"
        onClick={() => {
          void actions.perform(OPEN, {});
        }}
      >
        Effect Preview
      </button>
    </p>
  );
}
