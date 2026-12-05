/** Title and other data of the score (MuseScore: "Propiedades de la partitura"). */
import { createSignal, For } from "solid-js";

export interface ScoreData {
  title: string;
  composer: string;
  subtitle: string;
  lyricist: string;
  copyright: string;
}

const FIELDS: [keyof ScoreData, string][] = [["title", "Título"], ["subtitle", "Subtítulo"], ["composer", "Compositor"], ["lyricist", "Letrista"], ["copyright", "Derechos de autor"]];

export function ScoreDialog(props: { data: ScoreData; onCancel: () => void; onApply: (data: ScoreData) => void }) {
  const [data, setData] = createSignal({ ...props.data });
  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog score-dialog"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => { if (e.key === "Escape") props.onCancel(); }}
        onSubmit={(e) => {
          e.preventDefault();
          props.onApply(data());
        }}
      >
        <h2>Propiedades de la partitura</h2>
        <For each={FIELDS}>
          {([name, label]) => (
            <label>
              {label}
              <input name={name} value={props.data[name]} onInput={(e) => setData({ ...data(), [name]: e.currentTarget.value })} ref={(el) => name === "title" && queueMicrotask(() => el.select())} />
            </label>
          )}
        </For>
        <div class="actions">
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary">Aplicar</button>
        </div>
      </form>
    </div>
  );
}
