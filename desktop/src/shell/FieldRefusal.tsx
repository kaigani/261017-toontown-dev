// The refusal of a typed value, shown under a dialog's fields (ruling E-53; the status line shows it too).

export function FieldRefusal(props: { id: string; text: string | null }) {
  return props.text === null ? null : (
    <p className="field-problem" role="alert" data-tt-role="text" data-tt-id={`${props.id}.refusal`}>
      {props.text}
    </p>
  );
}
