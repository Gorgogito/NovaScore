/** Instrument list with mixer: one card per instrument, however many staves it has. */
import { For, Show } from "solid-js";
import { api } from "../api";
import { KEY_NAMES } from "../constants";
import { INSTRUMENTS, stavesOf } from "../instruments";
import type { Editor } from "../state/editor";
import { OCTAVE_BELOW, TUNINGS } from "../tab";
import { instruments, Part } from "../types";

const instrumentIndex = (p: Part, staves: number) => {
  if (p.percussion) return INSTRUMENTS.findIndex((i) => i.percussion);
  const tr = p.transpose;
  const sameTr = (i: (typeof INSTRUMENTS)[number]) => (i.transpose?.chromatic ?? 0) === (tr?.chromatic ?? 0) && (i.transpose?.diatonic ?? 0) === (tr?.diatonic ?? 0);
  const melodic = (f: (i: (typeof INSTRUMENTS)[number]) => boolean) => INSTRUMENTS.findIndex((i) => !i.percussion && i.program === p.program && f(i));
  const found = [melodic((i) => stavesOf(i).length === staves && i.clef === p.clef && sameTr(i)), melodic((i) => i.clef === p.clef), melodic(() => true)];
  return found.find((k) => k >= 0) ?? -1;
};

export function SidePanel(props: { ed: Editor }) {
  const { score, cursor, run, selectPart, addInstrument, newInstrument, setNewInstrument } = props.ed;
  /** First part and number of staves of every instrument (as strings, so that a card survives the edits). */
  const cards = () => instruments(score()!).map((r) => `${r[0]}:${r.length}`);

  /** The sound, transposition and clefs of the instrument chosen; the number of staves does not change. */
  const change = async (head: number, staves: number, k: number) => {
    const ins = INSTRUMENTS[k];
    if (!ins) return;
    const sameStaves = stavesOf(ins).length === staves;
    await run(api.updatePart(head, { program: ins.program, percussion: ins.percussion ?? false, transpose: ins.transpose ?? null, ...(sameStaves ? { clef: ins.clef } : {}), ...(staves === 1 ? { tuning: ins.tuning ?? null } : {}) }));
    if (sameStaves) for (let s = 1; s < staves; s++) await run(api.updatePart(head + s, { clef: stavesOf(ins)[s] }));
  };
  const split = async (head: number, staves: number) => {
    for (let s = staves - 1; s > 0; s--) await run(api.setJoined(head + s, false));
  };
  /** A single staff can become the lower staff of the instrument above it. */
  const canJoin = (head: number) => head > 0 && score()!.parts[head - 1].percussion === score()!.parts[head].percussion && !score()!.parts[head - 1].tuning && !score()!.parts[head].tuning;

  return (
    <div class="instruments">
      <For each={cards()}>
        {(card) => {
          const [i, n] = card.split(":").map(Number);
          const p = () => score()!.parts[i];
          return (
            <Show when={p()}>
              <div class="inst" classList={{ sel: cursor().part >= i && cursor().part < i + n }} onClick={() => { if (cursor().part < i || cursor().part >= i + n) selectPart(i); }}>
                <div class="inst-head">
                  <input class="inst-name" value={p().name} onChange={(e) => run(api.updatePart(i, { name: e.currentTarget.value }))} onClick={(e) => e.stopPropagation()} />
                  <button title="Quitar instrumento" disabled={cards().length < 2} onClick={(e) => { e.stopPropagation(); run(api.removePart(i)); }}>✕</button>
                </div>
                <select value={instrumentIndex(p(), n)} onClick={(e) => e.stopPropagation()} onChange={(e) => change(i, n, Number(e.currentTarget.value))}>
                  <Show when={instrumentIndex(p(), n) < 0}><option value="-1">Programa GM {p().program + 1}</option></Show>
                  <For each={INSTRUMENTS}>{(ins, k) => <option value={k()}>{ins.name}</option>}</For>
                </select>
                <Show when={n === 1}>
                  <select
                    class="tab-select"
                    title="Tablatura: dibuja un pentagrama de tablatura bajo el pentagrama"
                    value={(p().tab_only ? 10 : 0) + TUNINGS.findIndex((t) => t.strings.join() === (p().tuning ?? []).join())}
                    onClick={(e) => e.stopPropagation()}
                    onChange={(e) => { const v = Number(e.currentTarget.value); const only = v >= 10; const k = only ? v - 10 : v; run(api.updatePart(i, k >= 0 ? { tuning: TUNINGS[k].strings, tab_only: only, ...(TUNINGS[k].octave && !p().transpose ? { transpose: OCTAVE_BELOW } : {}) } : { tuning: null, tab_only: false })); }}
                  >
                    <option value="-1">{p().tuning && TUNINGS.findIndex((t) => t.strings.join() === p().tuning!.join()) < 0 ? "Tablatura (afinación propia)" : "Sin tablatura"}</option>
                    <For each={TUNINGS}>{(t, k) => <option value={k()}>Tablatura: {t.name}</option>}</For>
                    <For each={TUNINGS}>{(t, k) => <option value={10 + k()}>Solo tablatura: {t.name}</option>}</For>
                  </select>
                </Show>
                <select
                  class="tab-select"
                  title="Tonalidad propia de este instrumento (armadura de concierto). «La de la pieza» lo hace seguir la tonalidad y los cambios de la partitura. Las notas no se mueven: solo cambia la armadura que se dibuja"
                  value={p().key ? String(p().key!.fifths) : "x"}
                  onClick={(e) => e.stopPropagation()}
                  onChange={(e) => { const v = e.currentTarget.value; run(api.updatePart(i, { key: v === "x" ? null : Number(v) })); }}
                >
                  <option value="x">Tonalidad: la de la pieza</option>
                  <For each={KEY_NAMES}>{(name, k) => <option value={String(k() - 7)}>Tonalidad propia: {name}</option>}</For>
                </select>
                <Show when={n > 1}>
                  <button class="inst-staves" title="Cada pentagrama pasa a ser un instrumento aparte (las notas no cambian)" onClick={(e) => { e.stopPropagation(); split(i, n); }}>Separar los {n} pentagramas</button>
                </Show>
                <Show when={n === 1 && canJoin(i)}>
                  <button class="inst-staves" title="Este pentagrama pasa a ser parte del instrumento de arriba, con su nombre, sonido y volumen" onClick={(e) => { e.stopPropagation(); run(api.setJoined(i, true)); }}>Unir al instrumento de arriba</button>
                </Show>
                <div class="inst-mix" onClick={(e) => e.stopPropagation()}>
                  <button classList={{ on: p().muted }} title="Silenciar" onClick={() => run(api.updatePart(i, { muted: !p().muted }))}>M</button>
                  <button classList={{ on: p().solo, solo: p().solo }} title="Solo" onClick={() => run(api.updatePart(i, { solo: !p().solo }))}>S</button>
                  <input type="range" min="0" max="127" value={p().volume} title={`Volumen ${p().volume}`} onChange={(e) => run(api.updatePart(i, { volume: Number(e.currentTarget.value) }))} />
                </div>
              </div>
            </Show>
          );
        }}
      </For>
      <div class="inst-add">
        <select value={newInstrument()} onChange={(e) => setNewInstrument(Number(e.currentTarget.value))}>
          <For each={INSTRUMENTS}>{(ins, k) => <option value={k()}>{ins.name}</option>}</For>
        </select>
        <button class="primary" onClick={addInstrument}>+ Añadir</button>
      </div>
    </div>
  );
}
