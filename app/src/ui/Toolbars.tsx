import { For, Show } from "solid-js";
import { api } from "../api";
import type { AppContext } from "../appCommands";
import type { Registry } from "../commands";
import { KEY_NAMES, TIME_SIGS } from "../constants";
import { keyAt, timeAt } from "../types";
import { createCommandControls } from "./CommandControls";

export function Toolbars(props: { registry: Registry; ctx: AppContext }) {
  const { ed, assistant, fret, zoom } = props.ctx;
  const { Button, Buttons, Menu } = createCommandControls(props.registry);
  const ids = (prefix: string) => props.registry.all().filter((c) => c.id.startsWith(prefix)).map((c) => c.id);
  const score = ed.score;
  const cursor = ed.cursor;

  return (
    <>
      <header class="topbar">
        <div class="brand">Nova<span>Score</span></div>
        <Buttons ids={["file.new", "file.open", "file.save"]} />
        <span class="sep" />
        <Buttons ids={[...ids("file.import."), ...ids("file.export.")]} />
        <Menu heading="Partes en PDF…" title="Partes para los intérpretes: un PDF con la parte seleccionada, o un PDF por parte en una carpeta. Cada parte lleva su título, su paginación y los compases de silencio seguidos agrupados con su número" ids={ids("file.parts.")} />
        <span class="sep" />
        <Buttons ids={["edit.undo", "edit.redo"]} />
        <Show when={score()}>
          <Button id="chords.toggle" />
          <Show when={score()!.chords?.length}>
            <Button id="chords.refresh" />
          </Show>
        </Show>
        <span class="sep" />
        <Show when={score()}>
          <Menu heading="Acompañamiento…" title="Asistente: escribe una parte de acompañamiento a partir del cifrado de acordes (si no hay, se detecta)" ids={ids("assist.accompaniment.")} />
          <Menu heading="Continuar frase…" title="Asistente: alarga la melodía de la parte seleccionada repitiendo sus últimos compases como secuencia (por grados de la escala) o la cierra con la tónica" ids={ids("assist.continue.")} />
          <select class="assist-select" title="Cuántos acordes escribe «Armonizar…» por compás. Con dos, el compás solo se parte donde la melodía se mueve en su segunda mitad (3/4 nunca se parte)" value={String(assistant.chordsPerBar())} onChange={(e) => assistant.setChordsPerBar(Number(e.currentTarget.value))}>
            <option value="1">1 acorde/compás</option>
            <option value="2">2 acordes/compás</option>
            <option value="4">1 acorde/pulso</option>
          </select>
          <select class="assist-select" title="«Armonizar…» con tríadas, o también con séptimas: la de dominante (V7) se favorece y las demás salen cuando la melodía tiene su séptima; el primer y el último acorde siguen siendo tríadas. No afecta a las progresiones, que llevan lo que escribas (V7, ii7…)" value={assistant.sevenths() ? "7" : "3"} onChange={(e) => assistant.setSevenths(e.currentTarget.value === "7")}>
            <option value="3">Tríadas</option>
            <option value="7">Con séptimas</option>
          </select>
          <label class="field" title="«Armonizar…» puede usar primeras inversiones cuando hacen que el bajo se mueva por grados conjuntos (nunca en el primer ni el último acorde)"><input type="checkbox" checked={assistant.inversions()} onChange={(e) => assistant.setInversions(e.currentTarget.checked)} /> Inversiones</label>
          <Button id="assist.another" />
          <label class="field" title="«Armonizar…» puede usar dominantes de otros grados (V/vi, V/V…) donde la melodía tiene su sensible; siempre resuelven al grado que anuncian"><input type="checkbox" checked={assistant.secondary()} onChange={(e) => assistant.setSecondary(e.currentTarget.checked)} /> Dom. secundarias</label>
          <Menu heading="Armonizar…" title="Asistente: escribe el cifrado de acordes, un acorde por compás, analizando la melodía de la parte seleccionada o con una progresión clásica (números romanos). Después, «Acompañamiento» lo toca" ids={ids("assist.harmonize.")} />
          <Button id="assist.review" />
        </Show>
        <span class="sep" />
        <Button id="play.toggle" class="play" />
        <Show when={score()}>
          <label class="field">♩ =
            <input type="number" min="20" max="300" value={score()!.tempo} onChange={(e) => ed.run(api.setTempo(Number(e.currentTarget.value)))} />
          </label>
          <label class="field">Compás
            <select title="Compás desde el compás seleccionado hasta el siguiente cambio. Si hay notas en esos compases con otra duración se vacían." value={`${timeAt(score()!, cursor().m).num}/${timeAt(score()!, cursor().m).den}`} onChange={(e) => { const [n, d] = e.currentTarget.value.split("/").map(Number); ed.run(api.setTime(cursor().m, n, d)); }}>
              <For each={TIME_SIGS}>{(t) => <option value={t}>{t}</option>}</For>
            </select>
          </label>
          <label class="field">Tonalidad
            <select title="Tonalidad desde el compás seleccionado hasta el siguiente cambio (en el primer compás, la de toda la pieza). Elegir la que ya rige quita el cambio. Las notas no se mueven: solo cambian la armadura y las alteraciones que se dibujan." value={keyAt(score()!, cursor().m)} onChange={(e) => ed.run(api.setKey(cursor().m, Number(e.currentTarget.value)))}>
              <For each={KEY_NAMES}>{(n, i) => <option value={i() - 7}>{n}</option>}</For>
            </select>
          </label>
        </Show>
        <span class="grow" />
        <Button id="view.zoomOut" />
        <span class="zoom">{zoom()}%</span>
        <Button id="view.zoomIn" />
      </header>

      <div class="toolbar">
        <Button id="note.input" />
        <span class="sep" />
        <Buttons ids={ids("note.duration.")} class="glyph" />
        <Button id="note.dot" />
        <span class="sep" />
        <Buttons ids={["note.sharp", "note.natural", "note.flat"]} />
        <span class="sep" />
        <For each={[0, 1, 2, 3]}>{(v) => <Button id={`note.voice.${v + 1}`} class={`voice v${v}`} />}</For>
        <span class="sep" />
        <Button id="note.rest" />
        <Menu heading="Tuplet…" title="Convertir la selección en un grupo especial (tresillo: Ctrl+3)" ids={ids("note.tuplet.")} class="tuplet-select" />
        <Buttons ids={["note.tie", "mark.slur", "mark.crescendo", "mark.decrescendo", "mark.remove"]} />
        <select class="assist-select" title="Qué transpone «Transponer…»: toda la pieza, o desde el compás del cursor hasta el final (la armadura vuelve a cambiar en ese compás)" value={ed.transposeScope()} onChange={(e) => ed.setTransposeScope(e.currentTarget.value as "all" | "from")}>
          <option value="all">Toda la pieza</option>
          <option value="from">Desde el compás del cursor</option>
        </select>
        <Menu heading="Transponer…" title="Transpone todas las partes con altura, con su armadura (la más cercana a la nueva tónica) y el cifrado de acordes. Las notas se escriben con la armadura nueva; las cuerdas fijadas en la tablatura se sueltan" ids={ids("edit.transpose.")} />
        <Buttons ids={["edit.semitoneUp", "edit.semitoneDown", "edit.delete", "edit.addMeasures"]} />
      </div>

      <div class="toolbar palette">
        <span class="label">Dinámicas</span>
        <Buttons ids={ids("mark.dynamic.")} class="dyn" />
        <span class="sep" />
        <span class="label">Articulaciones</span>
        <Buttons ids={ids("mark.artic.")} />
        <Show when={fret.tuning()}>
          <span class="sep" />
          <span class="label">Tablatura</span>
          <Buttons ids={["tab.fret", "tab.hammer", "tab.slide", ...ids("tab.bend.")]} />
        </Show>
        <span class="sep" />
        <span class="label">Líneas</span>
        <Buttons ids={ids("mark.line.")} />
        <span class="sep" />
        <span class="label">Repeticiones</span>
        <Buttons ids={["mark.repeatStart", "mark.repeatEnd", "mark.volta1", "mark.volta2"]} />
        <span class="sep" />
        <span class="label">Saltos</span>
        <Buttons ids={["mark.segno", "mark.coda", "mark.toCoda", "mark.fine"]} />
        <Menu heading="Salto…" title="Salto al final del compás seleccionado (elegir el mismo otra vez lo quita)" ids={ids("mark.jump.")} class="tuplet-select" />
        <span class="hint">Afectan a las notas seleccionadas (Mayús+flechas)</span>
      </div>
    </>
  );
}
