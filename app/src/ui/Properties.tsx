/** Properties of what is selected: the mark picked with the mouse, or the notes selected (or under the cursor). */
import { For, Match, Show, Switch } from "solid-js";
import { adjustOf, adjustOfMark, hexColor, itemOf, rgbColor, type Item } from "../adjust";
import { findEvent, toRef, type Mark } from "../selection";
import type { Editor } from "../state/editor";
import { fontOf } from "../textStyle";
import { measureNumber, type Adjust, type AdjustPatch, type BeamMode, type Score, type SpannerKind, type StemDir, type StyleKind } from "../types";

const LINE_NAMES: Partial<Record<SpannerKind, string>> = {
  slur: "Ligadura de expresión", volta: "Casilla", crescendo: "Regulador (crescendo)", decrescendo: "Regulador (diminuendo)",
  pedal: "Pedal", trill: "Trino", ritardando: "Ritardando", accelerando: "Accelerando",
};

function titleOf(s: Score, m: Mark): string {
  if (m.type === "spanner") return LINE_NAMES[m.spanner.kind] ?? "Línea de octava";
  if (m.type === "rehearsal") return `Marca de ensayo «${s.parts[0]?.measures[m.measure]?.rehearsal ?? ""}»`;
  if (m.type === "frame") return `Marco antes del compás ${measureNumber(s, m.measure) ?? m.measure + 1}`;
  const ev = findEvent(s, m.ref);
  if (m.type === "dynamic") return `Dinámica ${ev?.dynamic ?? ""}`;
  const [name, text] = m.type === "system" ? ["Texto de sistema", ev?.system_text] : m.type === "expression" ? ["Texto de expresión", ev?.expression] : ["Texto de pentagrama", ev?.text];
  return `${name} «${text ?? ""}»`;
}

export function Properties(props: { ed: Editor }) {
  const { ed } = props;
  // what is on screen: in a part, its own adjustments
  const score = () => ed.viewed()!;
  /** The notes and rests the panel acts on when no mark is picked. */
  const refs = () => (ed.selection()?.refs ?? [toRef(ed.cursor())]).filter((r) => findEvent(score(), r));
  const notes = (): Item[] => refs().map((at) => ({ type: "event", at, of: "note" }));
  const shown = (): Adjust => {
    const m = ed.mark();
    if (m) return adjustOfMark(score(), m);
    const first = refs()[0];
    return first ? adjustOf(findEvent(score(), first), "note") : {};
  };
  const change = (patch: AdjustPatch) => {
    const m = ed.mark();
    return m?.type === "frame" ? undefined : ed.adjust(m ? [itemOf(m)] : notes(), patch);
  };
  const frame = () => {
    const m = ed.mark();
    return m?.type === "frame" ? { measure: m.measure, ...score().parts[0].measures[m.measure].frame! } : null;
  };
  /** The kind of text style of the mark picked, when it is a text. */
  const textKind = (): StyleKind | null => {
    const t = ed.mark()?.type;
    return t === "text" ? "staff" : t === "system" || t === "expression" || t === "rehearsal" ? t : null;
  };
  const spanner = () => {
    const m = ed.mark();
    return m?.type === "spanner" ? m.spanner : null;
  };

  /** A distance in staff spaces. */
  const Distance = (p: { name: "x" | "y" | "x2" | "y2" | "bulge"; label: string }) => (
    <label class="prop">
      <span>{p.label}</span>
      <input type="number" step="0.1" min="-100" max="100" data-prop={p.name} value={(shown()[p.name] ?? 0) / 10}
        onChange={(e) => Number.isFinite(e.currentTarget.valueAsNumber) && change({ [p.name]: Math.round(e.currentTarget.valueAsNumber * 10) })} />
    </label>
  );

  return (
    <div class="properties">
      <Show when={ed.mark() || refs().length} fallback={<p class="hint">Nada seleccionado.</p>}>
        <Show when={!frame()} fallback={
          <>
            <h3>{titleOf(score(), ed.mark()!)}</h3>
            <label class="prop">
              <span>Altura (espacios)</span>
              <input type="number" step="0.5" min="2" max="100" data-prop="height" value={frame()!.height / 10}
                onChange={(e) => Number.isFinite(e.currentTarget.valueAsNumber) && ed.setFrame(frame()!.measure, { height: Math.round(e.currentTarget.valueAsNumber * 10), text: frame()!.text })} />
            </label>
            <textarea rows="4" data-prop="frame-text" value={frame()!.text ?? ""} onChange={(e) => ed.setFrame(frame()!.measure, { height: frame()!.height, text: e.currentTarget.value })} />
            <button data-prop="remove" onClick={() => ed.deleteMark()}>Quitar el marco</button>
            <p class="hint">La fuente de los marcos se elige en Archivo ▸ Estilo de la partitura.</p>
          </>
        }>
        <h3>
          <Show when={ed.mark()} fallback={refs().length === 1 ? (findEvent(score(), refs()[0])?.kind === "rest" ? "Silencio" : "Nota") : `${refs().length} notas y silencios`}>
            {titleOf(score(), ed.mark()!)}
          </Show>
        </h3>
        <label class="prop check">
          <input type="checkbox" data-prop="visible" checked={!shown().hidden} onChange={(e) => change({ hidden: !e.currentTarget.checked })} />
          <span>Visible (si no, se ve gris aquí y no se imprime)</span>
        </label>
        <label class="prop">
          <span>Color</span>
          <input type="color" data-prop="color" value={shown().color ? hexColor(shown().color!) : "#1d1d1f"} onChange={(e) => change({ color: rgbColor(e.currentTarget.value) })} />
          <button data-prop="usual" disabled={!shown().color} onClick={() => change({ color: [] })}>El de siempre</button>
        </label>
        <Switch>
          <Match when={ed.mark()}>
            <h4>Posición (en espacios del pentagrama)</h4>
            <Distance name="x" label="Horizontal →" />
            <Distance name="y" label="Vertical ↓" />
            <Show when={spanner() && spanner()!.kind !== "volta"}>
              <h4>Extremo derecho</h4>
              <Distance name="x2" label="Horizontal →" />
              <Distance name="y2" label="Vertical ↓" />
            </Show>
            <Show when={spanner()?.kind === "slur"}>
              <Distance name="bulge" label="Curvatura" />
            </Show>
            <Show when={textKind()}>
              <h4>Texto</h4>
              <label class="prop">
                <span>Tamaño (pt)</span>
                <input type="number" min="4" max="96" data-prop="size" placeholder="del estilo" value={shown().size ?? ""} onChange={(e) => change({ size: Math.round(e.currentTarget.valueAsNumber) || 0 })} />
              </label>
              <label class="prop check">
                <input type="checkbox" data-prop="bold" checked={fontOf(score(), textKind()!, shown()).weight > 500} onChange={(e) => change({ bold: e.currentTarget.checked })} />
                <span>Negrita</span>
              </label>
              <label class="prop check">
                <input type="checkbox" data-prop="italic" checked={fontOf(score(), textKind()!, shown()).italic} onChange={(e) => change({ italic: e.currentTarget.checked })} />
                <span>Cursiva</span>
              </label>
            </Show>
            <button data-prop="reset" onClick={() => change({ reset: true })}>Restablecer</button>
            <p class="hint">Arrastra el elemento en la partitura, o muévelo con las flechas (Ctrl: de espacio en espacio).</p>
          </Match>
          <Match when={true}>
            <label class="prop">
              <span>Plica</span>
              <select data-prop="stem" value={ed.cursorEvent()?.stem ?? ""} onChange={(e) => ed.setStem((e.currentTarget.value || null) as StemDir | null)}>
                <For each={[["", "Automática"], ["up", "Hacia arriba"], ["down", "Hacia abajo"]]}>{([v, t]) => <option value={v}>{t}</option>}</For>
              </select>
            </label>
            <label class="prop">
              <span>Viga</span>
              <select data-prop="beam" value={ed.cursorEvent()?.beam ?? ""} onChange={(e) => ed.setBeam((e.currentTarget.value || null) as BeamMode | null)}>
                <For each={[["", "Automática"], ["begin", "Empieza aquí"], ["mid", "Unida"], ["none", "Sin viga"]]}>{([v, t]) => <option value={v}>{t}</option>}</For>
              </select>
            </label>
          </Match>
        </Switch>
        </Show>
      </Show>
    </div>
  );
}
