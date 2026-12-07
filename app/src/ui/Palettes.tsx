/** The palettes of the left panel: collapsible groups of symbols that act on the selection, with a search box. */
import { createSignal, For, Show } from "solid-js";
import type { AppContext } from "../appCommands";
import { labelOf, Registry } from "../commands";
import { api } from "../api";
import { tempoMarkAt } from "../types";
import { createCommandControls } from "./CommandControls";

interface Palette {
  name: string;
  ids: string[];
  /** Grid of symbols (default), wider symbols, or a list of names. */
  layout?: "wide" | "list";
  hint?: string;
}

const OPEN_KEY = "novascore.palettes.open";
const readOpen = (): string[] => {
  try {
    return JSON.parse(localStorage.getItem(OPEN_KEY) ?? "[]");
  } catch {
    return [];
  }
};

export function Palettes(props: { registry: Registry; ctx: AppContext }) {
  const { ed, fret } = props.ctx;
  const { Cell } = createCommandControls(props.registry);
  const ids = (prefix: string) => props.registry.all().filter((c) => c.id.startsWith(prefix)).map((c) => c.id);
  const [open, setOpen] = createSignal(new Set(readOpen()));
  const [query, setQuery] = createSignal("");
  const toggle = (name: string) => {
    const next = new Set(open());
    if (!next.delete(name)) next.add(name);
    setOpen(next);
    localStorage.setItem(OPEN_KEY, JSON.stringify([...next]));
  };

  const palettes: Palette[] = [
    { name: "Claves", ids: [...ids("clef.set."), "clef.remove"], hint: "Desde la nota seleccionada" },
    { name: "Armaduras", ids: ids("key.set."), layout: "wide", hint: "Desde el compás seleccionado" },
    { name: "Indicaciones de compás", ids: [...ids("time.set."), "measure.properties"], hint: "Desde el compás seleccionado" },
    { name: "Barras de compás", ids: [...ids("barline."), "mark.repeatStart", "mark.repeatEnd"], hint: "Al final del compás seleccionado" },
    { name: "Tempo", ids: [...ids("tempo.set."), "tempo.remove", "mark.line.ritardando", "mark.line.accelerando"], layout: "list", hint: "Desde la nota seleccionada" },
    { name: "Altura", ids: ids("mark.line.ottava") },
    { name: "Alteraciones", ids: ["note.doubleFlat", "note.flat", "note.natural", "note.sharp", "note.doubleSharp"] },
    { name: "Dinámicas", ids: [...ids("mark.dynamic."), "mark.crescendo", "mark.decrescendo"] },
    { name: "Articulaciones", ids: [...ids("mark.artic."), "mark.line.trill"] },
    { name: "Notas de adorno", ids: ["grace.acciaccatura", "grace.appoggiatura", "grace.grace4", "grace.grace16", "grace.grace32", "grace.slur"] },
    { name: "Arpegios, trémolos y glissandos", ids: ids("fx.") },
    { name: "Calderones y respiraciones", ids: ids("mark.hold.") },
    { name: "Líneas", ids: ["mark.slur", "mark.crescendo", "mark.decrescendo", "mark.line.pedal", "mark.line.trill", "mark.volta1", "mark.volta2", "mark.remove"] },
    { name: "Texto", ids: ["text.staff", "text.system", "text.expression", "text.rehearsal", "text.frame", "text.lyrics", "text.chord", "text.diagram", "text.fingering", "text.figured"] },
    { name: "Plicas y vigas", ids: ["stem.flip", "stem.up", "stem.down", "stem.auto", ...ids("beam.")] },
    { name: "Grupos irregulares", ids: ids("note.tuplet."), layout: "list" },
    { name: "Repeticiones y saltos", ids: ["mark.repeatStart", "mark.repeatEnd", "mark.volta1", "mark.volta2", "mark.segno", "mark.coda", "mark.toCoda", "mark.fine"] },
    { name: "Saltos (D.C., D.S.)", ids: ids("mark.jump."), layout: "list" },
    { name: "Saltos y página", ids: ["layout.systemBreak", "layout.pageBreak", "file.page"], layout: "list" },
    { name: "Tablatura", ids: ["tab.setup", "tab.fret", "tab.hammer", "tab.slide", ...ids("tab.bend."), "tab.release", "tab.prebend", "tab.prerelease", "tab.vibrato", "tab.palmmute", "tab.letring", "tab.dead", "tab.harmonic"] },
    { name: "Batería", ids: ids("drum."), layout: "list", hint: "En la entrada de notas (N), escribe el instrumento elegido" },
  ];
  // the tablature palette only when the instrument has one, the drum kit only on percussion
  const percussion = () => !!ed.score()?.parts[ed.cursor().part]?.percussion;
  const visible = () => palettes.filter((p) => (p.name !== "Tablatura" || !!fret.tuning()) && (p.name !== "Batería" || percussion()));
  const plain = (s: string) => s.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
  /** With a search, only the palettes with matches, already open and holding just them. */
  const shown = () => {
    const q = plain(query().trim());
    if (!q) return visible();
    return visible()
      .map((p) => (plain(p.name).includes(q) ? p : { ...p, ids: p.ids.filter((id) => plain(labelOf(props.registry.get(id))).includes(q)) }))
      .filter((p) => p.ids.length);
  };
  const isOpen = (name: string) => !!query().trim() || open().has(name);

  return (
    <div class="palettes">
      <input class="search" type="search" placeholder="Buscar en las paletas" value={query()} onInput={(e) => setQuery(e.currentTarget.value)} onKeyDown={(e) => { if (e.key === "Escape") { setQuery(""); e.currentTarget.blur(); } }} />
      <Show when={ed.score()}>
        <For each={shown()}>
          {(p) => (
            <section class="palette-group">
              <button class="palette-head" aria-expanded={isOpen(p.name)} onClick={() => toggle(p.name)}>
                <span class="arrow">{isOpen(p.name) ? "▾" : "▸"}</span>{p.name}
              </button>
              <Show when={isOpen(p.name)}>
                <div class={`palette-cells ${p.layout ?? "grid"}`}>
                  <For each={p.ids}>{(id) => <Cell id={id} text={p.layout === "list" || id === "measure.properties"} class={id === "measure.properties" ? "wide-cell" : undefined} />}</For>
                </div>
                <Show when={p.name === "Tempo"}>
                  <label class="field palette-extra">♩ =
                    <input type="number" min="20" max="300" value={tempoMarkAt(ed.score()!, ed.cursor().m, ed.cursor().start).bpm} onChange={(e) => ed.run(api.setTempoAt(ed.cursor().m, ed.cursor().start, Number(e.currentTarget.value)))} />
                  </label>
                </Show>
                <Show when={p.hint}><p class="palette-hint">{p.hint}</p></Show>
              </Show>
            </section>
          )}
        </For>
        <Show when={!shown().length}><p class="palette-hint">Nada coincide con la búsqueda.</p></Show>
      </Show>
    </div>
  );
}
