/** How each kind of text looks, and the header and footer of the pages (MuseScore: "Estilo"). */
import { createSignal, For, Show } from "solid-js";
import { TEXT_KINDS } from "../textStyle";
import type { HeaderFooter, Score, StyleKind, TextStyle } from "../types";

const FACES = ["Edwin", "Georgia", "Times New Roman", "Palatino Linotype", "Arial", "Verdana", "Segoe UI", "Courier New"];
const PLACES = ["Izquierda", "Centro", "Derecha"];
/** What a new header and footer start with: MuseScore's. */
const STARTING: HeaderFooter = { header: ["", "", "$p"], footer: ["", "$C", ""] };

type Styles = Partial<Record<StyleKind, TextStyle>>;

export function StyleDialog(props: { score: Score; onCancel: () => void; onApply: (styles: Styles, headerFooter: HeaderFooter | null) => void; onLoad: () => void; onSave: () => void }) {
  const [styles, setStyles] = createSignal<Styles>(structuredClone(props.score.text_styles ?? {}));
  const [own, setOwn] = createSignal(!!props.score.header_footer);
  const [page, setPage] = createSignal<HeaderFooter>(structuredClone(props.score.header_footer ?? STARTING));

  /** Change one value of a kind; an empty one goes back to the usual. */
  const set = (kind: StyleKind, patch: TextStyle) => {
    const next = { ...styles()[kind], ...patch };
    for (const k of Object.keys(next) as (keyof TextStyle)[]) if (next[k] === undefined || next[k] === "") delete next[k];
    setStyles({ ...styles(), [kind]: next });
  };
  const flag = (kind: StyleKind, name: "bold" | "italic") => {
    const usual = name === "bold" ? !!TEXT_KINDS[kind].bold : !!TEXT_KINDS[kind].italic;
    return (
      <input type="checkbox" data-style={`${kind}-${name}`} checked={styles()[kind]?.[name] ?? usual}
        onChange={(e) => set(kind, { [name]: e.currentTarget.checked === usual ? undefined : e.currentTarget.checked })} />
    );
  };
  const line = (part: "header" | "footer", i: number, text: string) => {
    const next = [...page()[part]] as HeaderFooter["header"];
    next[i] = text;
    setPage({ ...page(), [part]: next });
  };

  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog style-dialog"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => { if (e.key === "Escape") props.onCancel(); }}
        onSubmit={(e) => {
          e.preventDefault();
          props.onApply(Object.fromEntries(Object.entries(styles()).filter(([, s]) => Object.keys(s).length)), own() ? page() : null);
        }}
      >
        <h2>Estilo de la partitura</h2>
        <datalist id="faces">
          <For each={FACES}>{(f) => <option value={f} />}</For>
        </datalist>
        <table>
          <thead>
            <tr><th>Texto</th><th>Fuente</th><th title="Puntos; vacío: el de siempre">Tamaño</th><th>Negrita</th><th>Cursiva</th></tr>
          </thead>
          <tbody>
            <For each={Object.keys(TEXT_KINDS) as StyleKind[]}>
              {(kind) => (
                <tr>
                  <td>{TEXT_KINDS[kind].label}</td>
                  <td><input list="faces" data-style={`${kind}-face`} placeholder="La de siempre" value={styles()[kind]?.face ?? ""} onChange={(e) => set(kind, { face: e.currentTarget.value.trim() })} /></td>
                  <td><input type="number" min="4" max="96" data-style={`${kind}-size`} placeholder={String(TEXT_KINDS[kind].points)} value={styles()[kind]?.size ?? ""} onChange={(e) => set(kind, { size: Math.round(e.currentTarget.valueAsNumber) || undefined })} /></td>
                  <td>{flag(kind, "bold")}</td>
                  <td>{flag(kind, "italic")}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>

        <h3>Encabezado y pie de página</h3>
        <label class="check">
          <input type="checkbox" name="own" checked={own()} onChange={(e) => setOwn(e.currentTarget.checked)} />
          Propios (si no, solo «título — página» al pie cuando hay varias)
        </label>
        <Show when={own()}>
          <For each={[["header", "Encabezado"], ["footer", "Pie"]] as const}>
            {([part, label]) => (
              <div class="places">
                <span>{label}</span>
                <For each={PLACES}>
                  {(place, i) => <input name={`${part}-${i()}`} placeholder={place} title={`${label}: ${place.toLowerCase()}`} value={page()[part][i()]} onInput={(e) => line(part, i(), e.currentTarget.value)} />}
                </For>
              </div>
            )}
          </For>
          <label class="check">
            <input type="checkbox" name="header_first" checked={!!page().header_first} onChange={(e) => setPage({ ...page(), header_first: e.currentTarget.checked })} />
            Encabezado también en la primera página
          </label>
          <label class="check">
            <input type="checkbox" name="footer_first" checked={!page().no_footer_first} onChange={(e) => setPage({ ...page(), no_footer_first: !e.currentTarget.checked })} />
            Pie también en la primera página
          </label>
          <p class="hint">$p página (no en la primera) · $P página · $n total · $C derechos (primera) · $c derechos · $:workTitle: título · $:composer: compositor</p>
        </Show>

        <div class="actions">
          <button type="button" data-action="load" onClick={props.onLoad} title="Página, números de compás, textos, encabezado y pie de un archivo .mss">Cargar estilo…</button>
          <button type="button" data-action="save" onClick={props.onSave} title="Guarda en un archivo .mss el estilo ya aplicado">Guardar estilo…</button>
          <span class="grow" />
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary">Aplicar</button>
        </div>
      </form>
    </div>
  );
}
