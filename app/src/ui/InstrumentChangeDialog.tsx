import { createSignal, For, Show } from "solid-js";
import { FAMILIES, INSTRUMENTS } from "../instruments";
import type { InstrumentChange } from "../types";

/** Another instrument for a part from the measure of the cursor on. */
export function InstrumentChangeDialog(props: {
  part: string;
  /** Number of the measure, as printed. */
  measure: number;
  /** The change already written at that measure. */
  current?: InstrumentChange;
  onCancel: () => void;
  onApply: (change: Omit<InstrumentChange, "measure"> | null) => void;
}) {
  const found = () => INSTRUMENTS.findIndex((i) => i.name === props.current?.name);
  const [choice, setChoice] = createSignal(Math.max(0, found()));
  const [name, setName] = createSignal(props.current?.name ?? INSTRUMENTS[0].name);
  // a drum set cannot take over a pitched staff
  const choose = (k: number) => {
    setChoice(k);
    setName(INSTRUMENTS[k].name);
  };
  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog instrument-change-dialog"
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          const i = INSTRUMENTS[choice()];
          props.onApply({ name: name().trim() || i.name, program: i.program, transpose: i.transpose });
        }}
      >
        <h2>Cambio de instrumento</h2>
        <p>
          {props.part}, desde el compás {props.measure}. Las notas ya escritas conservan cómo suenan.
        </p>
        <label>Instrumento
          <select name="instrument" value={choice()} onChange={(e) => choose(Number(e.currentTarget.value))}>
            <For each={FAMILIES}>
              {(f) => (
                <optgroup label={f}>
                  <For each={INSTRUMENTS}>{(i, k) => <Show when={i.family === f && !i.percussion}><option value={k()}>{i.name}</option></Show>}</For>
                </optgroup>
              )}
            </For>
          </select>
        </label>
        <label>Texto sobre el pentagrama<input name="label" value={name()} onInput={(e) => setName(e.currentTarget.value)} /></label>
        <div class="actions">
          <Show when={props.current}>
            <button type="button" class="remove-change" onClick={() => props.onApply(null)}>Quitar el cambio</button>
          </Show>
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary">Aceptar</button>
        </div>
      </form>
    </div>
  );
}
