// Preferences, Display: the group "Final pictures" (06 §6.9; M7 C7.2b, design note 5 §5.4). Each control stages its value;
// the window's OK sends them, as every other field of it.
import { NumericField } from '../shell/NumericField';
import { OPTION_ROWS, type RendererDraft } from './rendererOptions';

const PREFIX = 'preferences.renderer';
const NO_PROJECT = 'Open a project to change these.';

export function FinalPictures({
  values,
  recommended,
  projectOpen,
  onChange,
}: {
  /** The kernel's values with the staged ones over them; null until they are read. */
  values: RendererDraft | null;
  recommended: number | null;
  projectOpen: boolean;
  onChange: (name: string, v: boolean | number) => void;
}) {
  return (
    <fieldset className="field-group" data-tt-role="group" data-tt-id={PREFIX}>
      <legend>Final pictures</legend>
      {!projectOpen && (
        <p className="field-hint" data-tt-role="text" data-tt-id={`${PREFIX}.noProject`}>
          {NO_PROJECT}
        </p>
      )}
      {values &&
        OPTION_ROWS.map((r) => {
          const id = `${PREFIX}.${r.name}`;
          const v = values[r.name];
          return (
            <div key={r.name} className="pref-field">
              <label htmlFor={id}>{r.label}</label>
              {r.kind === 'check' ? (
                <input
                  id={id}
                  type="checkbox"
                  checked={v === true}
                  data-tt-role="field"
                  data-tt-id={id}
                  data-tt-label={r.label}
                  data-tt-command="fx.renderer.options.set"
                  data-tt-params={JSON.stringify({ values: { [r.name]: v !== true } })}
                  onChange={(e) => {
                    onChange(r.name, e.target.checked);
                  }}
                />
              ) : (
                <NumericField
                  id={id}
                  inputId={id}
                  label={r.label}
                  role="field"
                  command="fx.renderer.options.set"
                  params={{ values: { [r.name]: v } }}
                  value={typeof v === 'number' ? v : 0}
                  range={r.range}
                  onCommit={(n) => {
                    onChange(r.name, n);
                  }}
                />
              )}
              <small className="pref-description">
                {r.note}
                {r.name === 'finalTextureCacheMB' && recommended !== null && (
                  <span data-tt-role="text" data-tt-id={`${id}.recommended`}>
                    {` Recommended here: at most ${String(recommended)} MB.`}
                  </span>
                )}
              </small>
            </div>
          );
        })}
    </fieldset>
  );
}
