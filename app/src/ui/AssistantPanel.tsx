/** The local assistant: chord symbols, harmonization, accompaniment, continuation and review. */
import type { AppContext } from "../appCommands";
import type { Registry } from "../commands";
import { createCommandControls } from "./CommandControls";

export function AssistantPanel(props: { registry: Registry; ctx: AppContext }) {
  const { assistant } = props.ctx;
  const { Cell, Cells, Menu } = createCommandControls(props.registry);
  const ids = (prefix: string) => props.registry.all().filter((c) => c.id.startsWith(prefix)).map((c) => c.id);

  return (
    <div class="assistant">
      <h3>Cifrado de acordes</h3>
      <Cell id="chords.toggle" text />
      <Cell id="chords.refresh" text />

      <h3>Armonizar</h3>
      <select title="Cuántos acordes escribe «Armonizar…» por compás. Con dos, el compás solo se parte donde la melodía se mueve en su segunda mitad (3/4 nunca se parte)" value={String(assistant.chordsPerBar())} onChange={(e) => assistant.setChordsPerBar(Number(e.currentTarget.value))}>
        <option value="1">1 acorde/compás</option>
        <option value="2">2 acordes/compás</option>
        <option value="4">1 acorde/pulso</option>
      </select>
      <select title="«Armonizar…» con tríadas, o también con séptimas: la de dominante (V7) se favorece y las demás salen cuando la melodía tiene su séptima; el primer y el último acorde siguen siendo tríadas. No afecta a las progresiones, que llevan lo que escribas (V7, ii7…)" value={assistant.sevenths() ? "7" : "3"} onChange={(e) => assistant.setSevenths(e.currentTarget.value === "7")}>
        <option value="3">Tríadas</option>
        <option value="7">Con séptimas</option>
      </select>
      <label class="check" title="«Armonizar…» puede usar primeras inversiones cuando hacen que el bajo se mueva por grados conjuntos (nunca en el primer ni el último acorde)"><input type="checkbox" checked={assistant.inversions()} onChange={(e) => assistant.setInversions(e.currentTarget.checked)} /> Inversiones</label>
      <label class="check" title="«Armonizar…» puede usar dominantes de otros grados (V/vi, V/V…) donde la melodía tiene su sensible; siempre resuelven al grado que anuncian"><input type="checkbox" checked={assistant.secondary()} onChange={(e) => assistant.setSecondary(e.currentTarget.checked)} /> Dom. secundarias</label>
      <Menu heading="Armonizar…" title="Escribe el cifrado de acordes analizando la melodía de la parte seleccionada, o con una progresión clásica (números romanos). Después, «Acompañamiento» lo toca" ids={ids("assist.harmonize.")} />
      <Cell id="assist.another" text />

      <h3>Acompañamiento</h3>
      <Cells ids={ids("assist.accompaniment.")} text />

      <h3>Continuar la melodía</h3>
      <Menu heading="Continuar frase…" title="Alarga la melodía de la parte seleccionada repitiendo sus últimos compases como secuencia (por grados de la escala) o la cierra con la tónica" ids={ids("assist.continue.")} />

      <h3>Revisión</h3>
      <Cell id="assist.review" text />
    </div>
  );
}
