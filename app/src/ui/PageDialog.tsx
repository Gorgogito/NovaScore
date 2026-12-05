/** Paper size, margins and staff size (MuseScore: "Configuración de página"). Lengths are shown in millimetres. */
import { createSignal, For } from "solid-js";
import { DEFAULT_SETUP } from "../paginate";
import type { PageSetup } from "../types";

const PAPERS: [name: string, width: number, height: number][] = [["A3", 297, 420], ["A4", 210, 297], ["A5", 148, 210], ["Carta", 215.9, 279.4], ["Oficio (Legal)", 215.9, 355.6]];
type Field = keyof PageSetup;

export function PageDialog(props: { page?: PageSetup; /** Name of the part whose page this is. */ part?: string; onCancel: () => void; onApply: (page: PageSetup | null) => void }) {
  const inMm = (p: PageSetup) => Object.fromEntries(Object.entries(p).map(([k, v]) => [k, v / 100])) as Record<Field, number>;
  const [values, setValues] = createSignal(inMm(props.page ?? DEFAULT_SETUP));
  const set = (patch: Partial<Record<Field, number>>) => setValues({ ...values(), ...patch });
  const landscape = () => values().width > values().height;
  const paper = () => PAPERS.find(([, w, h]) => Math.abs(Math.min(values().width, values().height) - w) < 0.2 && Math.abs(Math.max(values().width, values().height) - h) < 0.2)?.[0] ?? "";
  const choose = (name: string) => {
    const p = PAPERS.find((x) => x[0] === name);
    if (p) set(landscape() ? { width: p[2], height: p[1] } : { width: p[1], height: p[2] });
  };
  const setup = () => Object.fromEntries(Object.entries(values()).map(([k, v]) => [k, Math.max(0, Math.round((v || 0) * 100))])) as unknown as PageSetup;
  /** The same rule as `PageSetup::checked` in the core: the margins must leave 80 mm. */
  const fits = () => {
    const p = setup();
    return p.left + p.right + 8000 <= p.width && p.top + p.bottom + 8000 <= p.height;
  };
  const number = (field: Field, label: string, step: number, min: number) => (
    <label>
      {label}
      <input name={field} type="number" step={step} min={min} value={values()[field]} onChange={(e) => set({ [field]: Number(e.currentTarget.value) })} />
    </label>
  );
  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog page-dialog"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => { if (e.key === "Escape") props.onCancel(); }}
        onSubmit={(e) => {
          e.preventDefault();
          if (fits()) props.onApply(setup());
        }}
      >
        <h2>{props.part ? `Página de la parte «${props.part}»` : "Configuración de página"}</h2>
        <div class="grid">
          <label>
            Papel
            <select name="paper" value={paper()} onChange={(e) => choose(e.currentTarget.value)}>
              <option value="">Personalizado</option>
              <For each={PAPERS}>{([name]) => <option value={name} selected={paper() === name}>{name}</option>}</For>
            </select>
          </label>
          <label>
            Orientación
            <select name="orientation" value={landscape() ? "h" : "v"} onChange={(e) => { if ((e.currentTarget.value === "h") !== landscape()) set({ width: values().height, height: values().width }); }}>
              <option value="v">Vertical</option>
              <option value="h">Horizontal</option>
            </select>
          </label>
          {number("width", "Ancho (mm)", 0.1, 100)}
          {number("height", "Alto (mm)", 0.1, 100)}
          {number("left", "Margen izquierdo", 0.1, 0)}
          {number("right", "Margen derecho", 0.1, 0)}
          {number("top", "Margen superior", 0.1, 0)}
          {number("bottom", "Margen inferior", 0.1, 0)}
          {number("space", "Espacio entre líneas del pentagrama", 0.05, 1)}
        </div>
        <p class="hint">{fits() ? `Altura del pentagrama: ${(values().space * 4).toFixed(1)} mm.` : "Los márgenes no dejan sitio para la música."}</p>
        <div class="actions">
          <button type="button" name="reset" onClick={() => props.onApply(null)} title="Volver a la página de siempre de NovaScore">Predeterminada</button>
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary" disabled={!fits()}>Aplicar</button>
        </div>
      </form>
    </div>
  );
}
