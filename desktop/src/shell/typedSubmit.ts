// A dialog's OK that sends what was typed while the dialog is open (ruling E-53; M5 C5.2b round 1, ruling E-82 item 5:
// the cell dialogs' numbers as well as the text dialogs' names and notes).
import { useRef, useState } from 'react';

/** What a dialog that sends a typed value does at OK (ruling E-53): the kernel decides. `send` answers null when the
 *  value was taken (the dialog closes) or the refusal, which the dialog shows under its fields while it stays open with
 *  what was typed, the focus back in `focus`; a second OK while one is out is ignored. Typing clears the refusal. */
export function useTypedSubmit(focus: { current: HTMLElement | null }) {
  const [refusal, setRefusal] = useState<string | null>(null);
  const sending = useRef(false);
  const submit = (send: () => Promise<string | null>, done: () => void) => {
    if (sending.current) return;
    sending.current = true;
    void send().then((refused) => {
      sending.current = false;
      if (refused === null) {
        done();
        return;
      }
      setRefusal(refused);
      focus.current?.focus();
    });
  };
  return {
    refusal,
    submit,
    clear: () => {
      setRefusal(null);
    },
  };
}
