/** The two toolbars, laid out as in MuseScore Studio: parts, mixer and playback; then note input. */
import { For, Show } from "solid-js";
import { api } from "../api";
import type { AppContext } from "../appCommands";
import type { Registry } from "../commands";
import { measureLen, measureNumber, PPQ, tempoMarkAt, timeAt } from "../types";
import { createCommandControls } from "./CommandControls";

export function Toolbars(props: { registry: Registry; ctx: AppContext }) {
  const { ed, playback } = props.ctx;
  const { Cell, Cells, Menu } = createCommandControls(props.registry);
  const ids = (prefix: string) => props.registry.all().filter((c) => c.id.startsWith(prefix)).map((c) => c.id);
  const score = ed.score;
  /** Tempo mark in force at the cursor. */
  const mark = () => tempoMarkAt(score()!, ed.cursor().m, ed.cursor().start);
  /** "measure.beat" of the cursor. */
  const position = () => {
    const s = score();
    if (!s) return "";
    const c = ed.cursor();
    const beat = (PPQ * 4) / timeAt(s, c.m).den;
    // a pick-up bar is measure 0 and its beats are the last ones of a whole measure
    const offset = measureNumber(s, c.m) === null ? Math.max(0, timeAt(s, 0).num * beat - measureLen(s, 0)) : 0;
    return `${measureNumber(s, c.m) ?? 0}.${Math.floor((c.start + offset) / beat) + 1}`;
  };

  return (
    <>
      <header class="topbar">
        <div class="brand">Nova<span>Score</span></div>
        <Menu heading="Partes…" title="Partes para los intérpretes: un PDF con la parte seleccionada, o un PDF por parte en una carpeta" ids={ids("file.parts.")} />
        <Cell id="view.instruments" class="flat">Mezclador</Cell>
        <span class="grow" />
        <Cell id="play.rewind" class="flat">⏮</Cell>
        <Cell id="play.toggle" class="play" text />
        <Cell id="play.loop" class="flat" />
        <Cell id="play.metronome" class="flat" />
        <Cell id="play.countIn" class="flat" />
        <Menu heading={`${playback.speed()} %`} title="Velocidad de reproducción, sin cambiar el tempo escrito" class="speed" ids={ids("play.speed.")} />
        <span class="position" title="Compás y pulso del cursor">{position()}</span>
        <Show when={score()}>
          <label class="field" title="Tempo en el cursor (negras por minuto). Al cambiarlo se cambia la marca en vigor; para añadir un cambio usa la paleta Tempo">♩ =
            <input class="tempo" type="number" min="20" max="300" value={mark().bpm} onChange={(e) => ed.run(api.setTempoAt(mark().measure, mark().tick, Number(e.currentTarget.value)))} />
          </label>
        </Show>
        <span class="grow" />
        <Cell id="edit.undo" class="flat" />
        <Cell id="edit.redo" class="flat" />
      </header>

      <div class="toolbar note-bar">
        <Cell id="note.input" />
        <span class="sep" />
        <Cells ids={ids("note.duration.")} />
        <Cell id="note.dot" />
        <Cell id="note.doubleDot" />
        <Cell id="note.rest" />
        <span class="sep" />
        <Cells ids={["note.flat", "note.natural", "note.sharp"]} />
        <span class="sep" />
        <Cells ids={["note.tie", "mark.slur"]} />
        <span class="sep" />
        <Cells ids={["mark.artic.marcato", "mark.artic.accent", "mark.artic.tenuto", "mark.artic.staccato"]} />
        <span class="sep" />
        <Menu heading="Tuplet…" title="Convertir la selección en un grupo irregular (tresillo: Ctrl+3)" ids={ids("note.tuplet.")} class="tuplet-select" />
        <span class="sep" />
        <For each={[0, 1, 2, 3]}>{(v) => <Cell id={`note.voice.${v + 1}`} class={`voice v${v}`} />}</For>
      </div>
    </>
  );
}
