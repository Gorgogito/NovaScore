/** Instrument list with mixer. */
import { For, Show } from "solid-js";
import { api } from "../api";
import { KEY_NAMES } from "../constants";
import { INSTRUMENTS } from "../instruments";
import type { Editor } from "../state/editor";
import { OCTAVE_BELOW, TUNINGS } from "../tab";

const instrumentIndex = (program: number, clef: string, percussion: boolean, tr?: { diatonic: number; chromatic: number }) => {
  if (percussion) return INSTRUMENTS.findIndex((i) => i.percussion);
  const sameTr = (i: (typeof INSTRUMENTS)[number]) => (i.transpose?.chromatic ?? 0) === (tr?.chromatic ?? 0) && (i.transpose?.diatonic ?? 0) === (tr?.diatonic ?? 0);
  const exact = INSTRUMENTS.findIndex((i) => !i.percussion && i.program === program && i.clef === clef && sameTr(i));
  if (exact >= 0) return exact;
  const sameProgram = INSTRUMENTS.findIndex((i) => !i.percussion && i.program === program && i.clef === clef);
  return sameProgram >= 0 ? sameProgram : INSTRUMENTS.findIndex((i) => !i.percussion && i.program === program);
};

export function SidePanel(props: { ed: Editor }) {
  const { score, cursor, run, selectPart, addInstrument, newInstrument, setNewInstrument } = props.ed;
  return (
    <aside class="side">
      <h3>Instrumentos</h3>
      <For each={score()!.parts}>
        {(p, i) => (
          <div class="inst" classList={{ sel: cursor().part === i() }} onClick={() => selectPart(i())}>
            <div class="inst-head">
              <input class="inst-name" value={p.name} onChange={(e) => run(api.updatePart(i(), { name: e.currentTarget.value }))} onClick={(e) => e.stopPropagation()} />
              <button title="Quitar instrumento" disabled={score()!.parts.length < 2} onClick={(e) => { e.stopPropagation(); run(api.removePart(i())); }}>✕</button>
            </div>
            <select
              value={instrumentIndex(p.program, p.clef, p.percussion, p.transpose)}
              onClick={(e) => e.stopPropagation()}
              onChange={(e) => { const ins = INSTRUMENTS[Number(e.currentTarget.value)]; if (ins) run(api.updatePart(i(), { program: ins.program, clef: ins.clef, percussion: ins.percussion ?? false, transpose: ins.transpose ?? null, tuning: ins.tuning ?? null })); }}
            >
              <Show when={instrumentIndex(p.program, p.clef, p.percussion, p.transpose) < 0}><option value="-1">Programa GM {p.program + 1}</option></Show>
              <For each={INSTRUMENTS}>{(ins, k) => <option value={k()}>{ins.name}</option>}</For>
            </select>
            <select
              class="tab-select"
              title="Tablatura: dibuja un pentagrama de tablatura bajo el pentagrama"
              value={(p.tab_only ? 10 : 0) + TUNINGS.findIndex((t) => t.strings.join() === (p.tuning ?? []).join())}
              onClick={(e) => e.stopPropagation()}
              onChange={(e) => { const v = Number(e.currentTarget.value); const only = v >= 10; const k = only ? v - 10 : v; run(api.updatePart(i(), k >= 0 ? { tuning: TUNINGS[k].strings, tab_only: only, ...(TUNINGS[k].octave && !p.transpose ? { transpose: OCTAVE_BELOW } : {}) } : { tuning: null, tab_only: false })); }}
            >
              <option value="-1">{p.tuning && TUNINGS.findIndex((t) => t.strings.join() === p.tuning!.join()) < 0 ? "Tablatura (afinación propia)" : "Sin tablatura"}</option>
              <For each={TUNINGS}>{(t, k) => <option value={k()}>Tablatura: {t.name}</option>}</For>
              <For each={TUNINGS}>{(t, k) => <option value={10 + k()}>Solo tablatura: {t.name}</option>}</For>
            </select>
            <select
              class="tab-select"
              title="Tonalidad propia de esta parte (armadura de concierto). «La de la pieza» la hace seguir la tonalidad y los cambios de la partitura. Las notas no se mueven: solo cambia la armadura que se dibuja"
              value={p.key ? String(p.key.fifths) : "x"}
              onClick={(e) => e.stopPropagation()}
              onChange={(e) => { const v = e.currentTarget.value; run(api.updatePart(i(), { key: v === "x" ? null : Number(v) })); }}
            >
              <option value="x">Tonalidad: la de la pieza</option>
              <For each={KEY_NAMES}>{(n, k) => <option value={String(k() - 7)}>Tonalidad propia: {n}</option>}</For>
            </select>
            <div class="inst-mix" onClick={(e) => e.stopPropagation()}>
              <button classList={{ on: p.muted }} title="Silenciar" onClick={() => run(api.updatePart(i(), { muted: !p.muted }))}>M</button>
              <button classList={{ on: p.solo, solo: p.solo }} title="Solo" onClick={() => run(api.updatePart(i(), { solo: !p.solo }))}>S</button>
              <input type="range" min="0" max="127" value={p.volume} title={`Volumen ${p.volume}`} onChange={(e) => run(api.updatePart(i(), { volume: Number(e.currentTarget.value) }))} />
            </div>
          </div>
        )}
      </For>
      <div class="inst-add">
        <select value={newInstrument()} onChange={(e) => setNewInstrument(Number(e.currentTarget.value))}>
          <For each={INSTRUMENTS}>{(ins, k) => <option value={k()}>{ins.name}</option>}</For>
        </select>
        <button class="primary" onClick={addInstrument}>+ Añadir</button>
      </div>
    </aside>
  );
}
