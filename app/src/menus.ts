/** Which commands each menu offers, by id, ordered as in MuseScore Studio. Toolbars: `ui/Toolbars.tsx`; palettes: `ui/Palettes.tsx`. */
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
      items: ["file.new", "file.open", { label: "Abrir reciente", items: group("file.recent.") }, "file.save", "file.saveAs", "file.properties", "file.page", "file.style", S, { label: "Importar", items: group("file.import.") }, { label: "Exportar", items: group("file.export.") }, { label: "Partes en PDF", items: group("file.parts.") }, "file.print"],
    },
    {
      label: "Editar",
      items: ["edit.undo", "edit.redo", S, "edit.cut", "edit.copy", "edit.paste", "edit.repeat", S, "edit.delete", "measure.delete", S, { label: "Seleccionar", items: ["select.all", "select.measure", S, "edit.selectPrevious", "edit.selectNext", "select.staffUp", "select.staffDown", "select.toStart", "select.toEnd", S, "select.none"] }, S, "app.preferences"],
    },
    {
      label: "Ver",
      items: ["view.palettes", "view.properties", "view.instruments", "view.assistant", "view.pages", S, "view.concert", "view.mensural", "view.hideEmpty", "view.hideFirst", S, "view.zoomIn", "view.zoomOut", "view.zoomReset", { label: "Números de compás", items: group("numbers.") }, S, "play.toggle", "play.rewind", "play.loop", "play.metronome", "play.countIn", { label: "Velocidad de reproducción", items: group("play.speed.") }],
    },
    {
      label: "Añadir",
      items: [
        { label: "Notas", items: ["note.input", ...group("note.duration."), "note.dot", "note.doubleDot", S, "note.doubleFlat", "note.flat", "note.natural", "note.sharp", "note.doubleSharp", S, "note.rest", "note.tie"] },
        { label: "Grupos irregulares", items: group("note.tuplet.") },
        { label: "Compases", items: ["measure.insert", "measure.insertAfter", S, "measure.append", "edit.addMeasures"] }, { label: "Saltos de sistema y de página", items: ["layout.systemBreak", "layout.pageBreak"] }, S,
        { label: "Clave", items: [...group("clef.set."), "clef.remove"] }, { label: "Armadura", items: group("key.set.") }, { label: "Indicación de compás", items: group("time.set.") }, { label: "Barras de compás", items: group("barline.") }, "measure.properties", { label: "Tempo", items: [...group("tempo.set."), "tempo.remove"] }, { label: "Swing", items: group("swing.") }, S,
        { label: "Dinámica", items: group("mark.dynamic.") }, { label: "Articulación", items: group("mark.artic.") }, { label: "Calderones y respiraciones", items: group("mark.hold.") }, { label: "Notas de adorno", items: group("grace.") }, { label: "Arpegios, trémolos y glissandos", items: group("fx.") },
        { label: "Líneas", items: ["mark.slur", "mark.crescendo", "mark.decrescendo", S, ...group("mark.line.")] },
        { label: "Repeticiones", items: ["mark.repeatStart", "mark.repeatEnd", "mark.volta1", "mark.volta2"] },
        { label: "Saltos", items: ["mark.segno", "mark.coda", "mark.toCoda", "mark.fine", S, ...group("mark.jump.")] },
        { label: "Texto", items: ["text.staff", "text.system", "text.expression", "text.rehearsal", "text.frame", S, "text.lyrics", "text.chord", "text.diagram", "text.fingering", "text.figured"] },
        "instrument.change",
        { label: "Plicas y vigas", items: ["stem.flip", "stem.up", "stem.down", "stem.auto", S, ...group("beam.")] },
        { label: "Notación cruzada", items: ["staff.up", "staff.down"] },
        { label: "Tablatura", items: ["tab.setup", "tab.fret", "tab.hammer", "tab.slide", ...group("tab.bend."), "tab.release", "tab.prebend", "tab.prerelease", S, "tab.vibrato", "tab.palmmute", "tab.letring", "tab.dead", "tab.harmonic"] },
        { label: "Batería", items: group("drum.") },
      ],
    },
    {
      label: "Herramientas",
      items: [
        { label: "Transponer", items: ["edit.scope.all", "edit.scope.from", S, ...group("edit.transpose.")] },
        "edit.semitoneUp", "edit.semitoneDown", "edit.octaveUp", "edit.octaveDown", "note.enharmonic", "note.chordUp", "note.chordDown", S,
        { label: "Voz", items: group("note.voice.") }, S,
        { label: "Entrada MIDI", items: group("midi.") }, { label: "Salida MIDI", items: group("midiout.") }, "sound.soundfont", "sound.soundfontDefault", S,
        "mark.remove",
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
    { label: "Ayuda", items: ["help.shortcuts", "help.about"] },
  ];
}
