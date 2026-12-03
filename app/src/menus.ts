/** Which commands each menu offers, by id. Toolbars are laid out in `ui/Toolbars.tsx`. */
import type { Registry } from "./commands";

export const SEPARATOR = "-";
export type MenuEntry = string | { label: string; items: string[] };
export interface Menu {
  label: string;
  items: MenuEntry[];
}

export function buildMenus(registry: Registry): Menu[] {
  /** Ids that start with a prefix, in the order they were defined. */
  const group = (prefix: string) => registry.all().filter((c) => c.id.startsWith(prefix)).map((c) => c.id);
  const S = SEPARATOR;
  return [
    {
      label: "Archivo",
      items: ["file.new", "file.open", "file.save", S, { label: "Importar", items: group("file.import.") }, { label: "Exportar", items: group("file.export.") }, { label: "Partes en PDF", items: group("file.parts.") }],
    },
    {
      label: "Editar",
      items: ["edit.undo", "edit.redo", S, "edit.delete", { label: "Seleccionar", items: ["select.all", "select.measure", S, "edit.selectPrevious", "edit.selectNext", "select.staffUp", "select.staffDown", "select.toStart", "select.toEnd", S, "select.none"] }, S, "edit.semitoneUp", "edit.semitoneDown", "edit.octaveUp", "edit.octaveDown", { label: "Transponer", items: ["edit.scope.all", "edit.scope.from", S, ...group("edit.transpose.")] }, S, "edit.addMeasures"],
    },
    { label: "Ver", items: ["view.zoomIn", "view.zoomOut"] },
    {
      label: "Notas",
      items: ["note.input", "tab.fret", S, { label: "Duración", items: [...group("note.duration."), "note.dot"] }, { label: "Alteración", items: ["note.sharp", "note.natural", "note.flat"] }, "note.rest", "note.tie", S, { label: "Voz", items: group("note.voice.") }, { label: "Grupos irregulares", items: group("note.tuplet.") }],
    },
    {
      label: "Añadir",
      items: [
        "mark.slur", "mark.crescendo", "mark.decrescendo", "mark.remove", S,
        { label: "Dinámica", items: group("mark.dynamic.") }, { label: "Articulación", items: group("mark.artic.") }, { label: "Líneas", items: group("mark.line.") },
        { label: "Repeticiones", items: ["mark.repeatStart", "mark.repeatEnd", "mark.volta1", "mark.volta2"] },
        { label: "Saltos", items: ["mark.segno", "mark.coda", "mark.toCoda", "mark.fine", S, ...group("mark.jump.")] },
        { label: "Tablatura", items: ["tab.hammer", "tab.slide", ...group("tab.bend.")] },
        S, "text.staff", "text.lyrics", "text.chord",
      ],
    },
    {
      label: "Asistente",
      items: [
        "chords.toggle", "chords.refresh", S,
        { label: "Armonizar", items: group("assist.harmonize.") },
        { label: "Opciones de armonización", items: [...group("assist.perBar."), S, "assist.sevenths", "assist.inversions", "assist.secondary"] },
        "assist.another", S,
        { label: "Acompañamiento", items: group("assist.accompaniment.") }, { label: "Continuar frase", items: group("assist.continue.") },
        "assist.review",
      ],
    },
    { label: "Reproducir", items: ["play.toggle"] },
  ];
}
