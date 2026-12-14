// Paste Special with a motion point on the clipboard (05 §15; design note 10 §7; M6 C6.2b step 6): the properties of
// the copied point to paste onto the selected point(s), in 05's table. The rotation and scale properties are a
// keyframe's only: with a control point copied they are disabled with the reason. OK answers the options chosen
// (`MotionPointPasteOptions`, 01 §12.4); the caller sends `edit.pasteSpecial {options}`, which the kernel applies to the
// selected motion point (05 §15: the generic clipboard commands act on the point).
import { useState } from 'react';

import { Dialog } from '../shell/dialogs';
import {
  ALL_PIVOTS,
  initialOptions,
  POINT_PROPERTIES,
  rowOff,
  type PointPasteOptions,
  type TargetPivots,
} from './pointPaste';

export function PointPasteDialog(props: {
  keyframe: boolean;
  /** Whether some target takes a rotation pivot and a scale pivot (F-87); unknown: both. */
  pivots?: TargetPivots;
  onDone: (options: PointPasteOptions | null) => void;
}) {
  const pivots = props.pivots ?? ALL_PIVOTS;
  const [o, setO] = useState<PointPasteOptions>(() => initialOptions(props.keyframe, pivots));
  const groups = ['Motion', 'Rotation', 'Scale'] as const;
  return (
    <Dialog
      id="pointPaste"
      title="Paste Motion Point Properties"
      onCancel={() => {
        props.onDone(null);
      }}
      onSubmit={() => {
        props.onDone(o);
      }}
      submitLabel="OK"
      submitDisabled={!Object.values(o).some(Boolean)}
      command="edit.pasteSpecial"
    >
      {groups.map((g) => (
        <fieldset key={g}>
          <legend>{g}</legend>
          {POINT_PROPERTIES.filter(([, , group]) => group === g).map(([k, label, , keyOnly]) => {
            const reason = rowOff(k, keyOnly, props.keyframe, pivots);
            const off = reason !== null;
            return (
              <label key={k} {...(off ? { title: reason } : {})}>
                <input
                  type="checkbox"
                  checked={o[k]}
                  disabled={off}
                  data-tt-role="checkbox"
                  data-tt-id={`pointPaste.${k}`}
                  data-tt-gui-only="typing"
                  onChange={(e) => {
                    setO({ ...o, [k]: e.target.checked });
                  }}
                />{' '}
                {label}
              </label>
            );
          })}
        </fieldset>
      ))}
    </Dialog>
  );
}
