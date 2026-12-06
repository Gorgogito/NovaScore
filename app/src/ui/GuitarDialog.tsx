/** Tuning and capo of a fretted instrument. */
import { createSignal, For, Show } from "solid-js";
import { MAX_CAPO, presetOf, stringName, TUNING_PRESETS } from "../tab";

export function GuitarDialog(props: {
  part: string;
  /** Open strings, lowest first; none when the instrument has no tablature. */
  tuning?: number[];
  capo: number;
  onCancel: () => void;
  onApply: (tuning: number[] | null, capo: number, keepFrets: boolean) => void;
}) {
  const [strings, setStrings] = createSignal(props.tuning ? [...props.tuning] : null);
  const [capo, setCapo] = createSignal(props.capo);
  const [keep, setKeep] = createSignal(false);
  const changed = () => !!props.tuning && strings()!.join() !== props.tuning.join();
  const canKeep = () => !!props.tuning && strings()!.length === props.tuning.length;
  const preset = () => presetOf(strings() ?? []);
  const groups = [...new Set(TUNING_PRESETS.map((p) => p.group))];
  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog guitar-dialog"
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          props.onApply(strings(), capo(), keep() && canKeep() && changed());
        }}
      >
        <h2>Afinación y cejilla de «{props.part}»</h2>
        <label>
          Cejilla
          <select name="capo" value={capo()} onChange={(e) => setCapo(Number(e.currentTarget.value))}>
            <option value="0" selected={capo() === 0}>Sin cejilla</option>
            <For each={Array.from({ length: MAX_CAPO }, (_, k) => k + 1)}>{(f) => <option value={f} selected={capo() === f}>Traste {f}</option>}</For>
          </select>
        </label>
        <Show when={strings()} fallback={<p class="hint">Este instrumento no tiene tablatura. Actívala en el panel de instrumentos para elegir la afinación.</p>}>
          <label>
            Afinación
            <select
              name="tuning"
              value={preset()}
              onChange={(e) => {
                const k = Number(e.currentTarget.value);
                if (k >= 0) setStrings([...TUNING_PRESETS[k].strings]);
              }}
            >
              <option value="-1" selected={preset() < 0}>Personalizada</option>
              <For each={groups}>
                {(g) => (
                  <optgroup label={g}>
                    <For each={TUNING_PRESETS.map((p, k) => ({ ...p, k })).filter((p) => p.group === g)}>
                      {(p) => <option value={p.k} selected={preset() === p.k}>{p.name} ({p.strings.map((m) => stringName(m, false)).join(" ")})</option>}
                    </For>
                  </optgroup>
                )}
              </For>
            </select>
          </label>
          <div class="grid">
            <For each={Array.from({ length: strings()!.length }, (_, k) => k)}>
              {(k) => (
                <label>
                  Cuerda {strings()!.length - k}
                  <select name={`string${strings()!.length - k}`} value={strings()![k]} onChange={(e) => setStrings(strings()!.map((m, j) => (j === k ? Number(e.currentTarget.value) : m)))}>
                    <For each={Array.from({ length: 73 }, (_, n) => 16 + n)}>{(m) => <option value={m} selected={strings()![k] === m}>{stringName(m, true)}</option>}</For>
                  </select>
                </label>
              )}
            </For>
          </div>
          <label class="check">
            <input type="checkbox" name="keep" checked={keep()} disabled={!changed() || !canKeep()} onChange={(e) => setKeep(e.currentTarget.checked)} />
            Conservar los trastes (cambian las notas)
          </label>
        </Show>
        <p class="hint">
          {capo() ? "Con cejilla, las notas y los trastes se escriben como si fuera la cejuela; suenan más agudos. " : ""}
          {changed() && !keep() ? "Se conservan las notas y se vuelven a calcular los trastes." : ""}
        </p>
        <div class="actions">
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary">Aplicar</button>
        </div>
      </form>
    </div>
  );
}
