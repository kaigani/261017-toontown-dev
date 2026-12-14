// Cut Special on pegs or elements (05 §15; design note 10 §7; M6 C6.2b step 6): the channels keyed on the selected
// nodes, each a box, all chosen at first. OK answers the channels chosen; the caller sends `anim.channel.cut {nodeIds,
// channels}` (the keys of those channels copied, then removed: one undo step, "Cut Special").
import { useState } from 'react';

import { Dialog } from '../shell/dialogs';
import { channelLabel } from './channelCut';

export function ChannelCutDialog(props: {
  channels: readonly string[];
  onDone: (channels: string[] | null) => void;
}) {
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set(props.channels));
  return (
    <Dialog
      id="channelCut"
      title="Cut Channel Keys"
      onCancel={() => {
        props.onDone(null);
      }}
      onSubmit={() => {
        props.onDone(props.channels.filter((c) => chosen.has(c)));
      }}
      submitLabel="OK"
      submitDisabled={chosen.size === 0}
      command="anim.channel.cut"
    >
      {props.channels.length === 0 ? (
        <p data-tt-id="channelCut.none">The selected pegs and elements have no keys to cut.</p>
      ) : (
        <fieldset>
          <legend>Channels to cut</legend>
          {props.channels.map((c) => (
            <label key={c} style={{ display: 'block' }}>
              <input
                type="checkbox"
                checked={chosen.has(c)}
                data-tt-role="checkbox"
                data-tt-id={`channelCut.${c}`}
                data-tt-gui-only="typing"
                onChange={(e) => {
                  const next = new Set(chosen);
                  if (e.target.checked) next.add(c);
                  else next.delete(c);
                  setChosen(next);
                }}
              />{' '}
              {channelLabel(c)}
            </label>
          ))}
        </fieldset>
      )}
    </Dialog>
  );
}
