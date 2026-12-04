/** Title and composer of the score (MuseScore: "Propiedades de la partitura"). */
import { createSignal } from "solid-js";

export function ScoreDialog(props: { title: string; composer: string; onCancel: () => void; onApply: (title: string, composer: string) => void }) {
  const [title, setTitle] = createSignal(props.title);
  const [composer, setComposer] = createSignal(props.composer);
  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog score-dialog"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => { if (e.key === "Escape") props.onCancel(); }}
        onSubmit={(e) => {
          e.preventDefault();
          props.onApply(title(), composer());
        }}
      >
        <h2>Propiedades de la partitura</h2>
        <label>Título<input name="title" value={title()} onInput={(e) => setTitle(e.currentTarget.value)} ref={(el) => queueMicrotask(() => el.select())} /></label>
        <label>Compositor<input name="composer" value={composer()} onInput={(e) => setComposer(e.currentTarget.value)} /></label>
        <div class="actions">
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary">Aplicar</button>
        </div>
      </form>
    </div>
  );
}
