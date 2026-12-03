/** Length of a measure on its own: pick-up bar or irregular bar (MuseScore: "Propiedades del compás"). */
import { createSignal, For } from "solid-js";
import { measureLen, measureNumber, PPQ, Score, timeAt } from "../types";

export function MeasureDialog(props: { score: Score; measure: number; onCancel: () => void; onApply: (ticks: number | null) => void }) {
  const nominal = () => timeAt(props.score, props.measure);
  const whole = PPQ * 4;
  /** The current length as a fraction, with the denominator of the signature when it fits. */
  const current = () => {
    const len = measureLen(props.score, props.measure);
    const den = [nominal().den, 4, 8, 16].find((d) => (len * d) % whole === 0) ?? 64;
    return { num: (len * den) / whole, den };
  };
  const [num, setNum] = createSignal(current().num);
  const [den, setDen] = createSignal(current().den);
  const ticks = () => (num() * whole) / den();
  const valid = () => Number.isInteger(num()) && num() >= 1 && ticks() <= Math.max(whole * 4, (nominal().num * whole) / nominal().den);
  const label = () => (measureNumber(props.score, props.measure) === null ? "Anacrusa" : `Compás ${measureNumber(props.score, props.measure)}`);

  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog measure-dialog"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => { if (e.key === "Escape") props.onCancel(); }}
        onSubmit={(e) => {
          e.preventDefault();
          if (valid()) props.onApply(ticks());
        }}
      >
        <h2>Propiedades del compás</h2>
        <p>{label()} · indicación de compás {nominal().num}/{nominal().den}</p>
        <label>Duración real
          <span class="fraction">
            <input class="num" type="number" min="1" max="64" value={num()} onInput={(e) => setNum(Number(e.currentTarget.value))} autofocus />
            /
            <select class="den" value={den()} onChange={(e) => setDen(Number(e.currentTarget.value))}>
              <For each={[1, 2, 4, 8, 16]}>{(d) => <option value={d}>{d}</option>}</For>
              {den() > 16 && <option value={den()}>{den()}</option>}
            </select>
          </span>
        </label>
        <p class="hint">Un primer compás más corto que su indicación es una anacrusa y no se numera. Si se acorta, las notas que no caben se recortan o se borran.</p>
        <div class="actions">
          <button type="button" onClick={() => props.onApply(null)}>Según la indicación</button>
          <span class="grow" />
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary" disabled={!valid()}>Aplicar</button>
        </div>
      </form>
    </div>
  );
}
