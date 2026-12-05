import { createSignal, For } from "solid-js";
import { KEY_NAMES, TIME_SIGS } from "../constants";
import { starterOf, TEMPLATES } from "../instruments";

export function NewDialog(props: {
  onCancel: () => void;
  onCreate: (title: string, composer: string, num: number, den: number, fifths: number, measures: number, ensemble: ReturnType<typeof starterOf>) => void;
}) {
  const [title, setTitle] = createSignal("Sin título");
  const [composer, setComposer] = createSignal("");
  const [time, setTime] = createSignal("4/4");
  const [fifths, setFifths] = createSignal(0);
  const [measures, setMeasures] = createSignal(16);
  const [template, setTemplate] = createSignal(0);
  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog"
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          const [n, d] = time().split("/").map(Number);
          props.onCreate(title(), composer(), n, d, fifths(), measures(), starterOf(TEMPLATES[template()]));
        }}
      >
        <h2>Nueva partitura</h2>
        <label>Título<input value={title()} onInput={(e) => setTitle(e.currentTarget.value)} autofocus /></label>
        <label>Compositor<input value={composer()} onInput={(e) => setComposer(e.currentTarget.value)} /></label>
        <label>Plantilla
          <select name="template" value={template()} onChange={(e) => setTemplate(Number(e.currentTarget.value))}>
            <For each={TEMPLATES}>{(t, i) => <option value={i()}>{t.name}</option>}</For>
          </select>
        </label>
        <label>Compás
          <select value={time()} onChange={(e) => setTime(e.currentTarget.value)}>
            <For each={TIME_SIGS}>{(t) => <option>{t}</option>}</For>
          </select>
        </label>
        <label>Tonalidad
          <select value={fifths()} onChange={(e) => setFifths(Number(e.currentTarget.value))}>
            <For each={KEY_NAMES}>{(n, i) => <option value={i() - 7}>{n}</option>}</For>
          </select>
        </label>
        <label>Compases
          <input type="number" min="1" max="500" value={measures()} onInput={(e) => setMeasures(Number(e.currentTarget.value) || 1)} />
        </label>
        <div class="actions">
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary">Crear</button>
        </div>
      </form>
    </div>
  );
}
