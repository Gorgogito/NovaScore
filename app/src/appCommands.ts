/** Every command of NovaScore. To add one: define it here and name its id in `menus.ts` (menu, toolbar). */
import { DRUMS } from "./drum";
import { RECENT_MAX, recentLabel } from "./fileTypes";
import { MIDI_MAX, type MidiInput } from "./state/midiTypes";
import { api } from "./api";
import { Command, createRegistry, type RegistryOptions } from "./commands";
import { BASE, DUR_LABEL, KEY_NAMES, LETTER_STEP, TIME_SIGS } from "./constants";
import { instruments, clefAt, ArticKind, BeamMode, Numbering, BarlineKind, BreathKind, EffectKind, EventData, GuitarKind, FermataKind, GraceKind, HoldKind, DYNAMICS, Jump, JUMP_TEXT, keyAt, SpannerKind, swingAt, tempoMarkAt, timeAt } from "./types";
import type { Assistant } from "./state/assistant";
import type { Editor } from "./state/editor";
import type { Files } from "./state/files";
import type { Fret } from "./state/fret";
import { SPEEDS, type Playback } from "./state/playback";
import { open } from "@tauri-apps/plugin-dialog";
import type { TextEntry } from "./state/textEntry";

export type Panel = "palettes" | "properties" | "instruments" | "assistant";
export type Help = "shortcuts" | "about" | "preferences";

export interface AppContext {
  /** Tab of the left panel (`null`: panel hidden). */
  panel: () => Panel | null;
  setPanel: (p: Panel | null) => void;
  help: () => Help | null;
  setHelp: (h: Help | null) => void;
  /** «Propiedades del compás» open. */
  measureDialog: () => boolean;
  setMeasureDialog: (open: boolean) => void;
  midi: MidiInput;
  scoreDialog: () => boolean;
  setScoreDialog: (open: boolean) => void;
  setPageDialog: (open: boolean) => void;
  setStyleDialog: (open: boolean) => void;
  setChangeDialog: (open: boolean) => void;
  setGuitarDialog: (open: boolean) => void;
  ed: Editor;
  files: Files;
  assistant: Assistant;
  fret: Fret;
  text: TextEntry;
  playback: Playback;
  zoom: () => number;
  setZoom: (z: number) => void;
}

export const TUPLETS: [actual: number, normal: number, name: string, key?: string][] = [
  [3, 2, "Tresillo", "Ctrl+3"], [5, 4, "Quintillo", "Ctrl+5"], [6, 4, "Seisillo", "Ctrl+6"], [7, 4, "Septillo", "Ctrl+7"], [7, 8, "Septillo"], [2, 3, "Dosillo"], [4, 3, "Cuatrillo"],
];
const DUR_NAMES: Record<number, string> = { 1: "Semifusa", 2: "Fusa", 3: "Semicorchea", 4: "Corchea", 5: "Negra", 6: "Blanca", 7: "Redonda", 8: "Cuadrada (breve)" };
export const TRANSPOSITIONS: [number, string][] = [
  [1, "+1 semitono"], [2, "+2 (un tono)"], [3, "+3 (tercera menor)"], [5, "+5 (cuarta)"], [7, "+7 (quinta)"], [12, "+12 (octava)"],
  [-1, "−1 semitono"], [-2, "−2 (un tono)"], [-3, "−3 (tercera menor)"], [-5, "−5 (cuarta)"], [-7, "−7 (quinta)"], [-12, "−12 (octava)"],
];
const CONTINUATIONS: [id: string, label: string, phrase: number, steps: number, kind?: "semitones" | "invert"][] = [
  ["down1", "Secuencia descendente (último compás)", 1, -1], ["down2", "Secuencia descendente (2 compases)", 2, -1], ["down4", "Secuencia descendente (4 compases)", 4, -1],
  ["up1", "Secuencia ascendente (último compás)", 1, 1], ["up2", "Secuencia ascendente (2 compases)", 2, 1], ["up4", "Secuencia ascendente (4 compases)", 4, 1],
  ["dominant", "Modular a la dominante (+7, 2 compases)", 2, 7, "semitones"], ["subdominant", "Modular a la subdominante (+5, 2 compases)", 2, 5, "semitones"], ["tone", "Modular un tono más arriba (+2, 2 compases)", 2, 2, "semitones"],
  ["invert", "Inversión en espejo (2 compases)", 2, 1, "invert"], ["cadence", "Terminar con la tónica", 0, 0],
];
const HARMONIES: [id: string, label: string, minor: boolean, progression?: string][] = [
  ["major", "Melodía en mayor", false], ["minor", "Melodía en menor", true],
  ["cadence", "I–IV–V–I", false, "I-IV-V-I"], ["pop", "I–V–vi–IV", false, "I-V-vi-IV"], ["fifties", "I–vi–IV–V (años 50)", false, "I-vi-IV-V"], ["jazz", "ii–V–I", false, "ii-V-I"],
  ["pachelbel", "Canon de Pachelbel", false, "I-V-vi-iii-IV-I-IV-V"], ["blues", "Blues de 12 compases", false, "I7-I7-I7-I7-IV7-IV7-I7-I7-V7-IV7-I7-V7"],
  ["minorCadence", "i–iv–V–i (menor)", true, "i-iv-V-i"], ["andalusian", "Cadencia andaluza (menor)", true, "i-bVII-bVI-V"], ["minorLoop", "i–VI–III–VII (menor)", true, "i-bVI-bIII-bVII"],
];
const ARTICULATIONS: [ArticKind, button: string, label: string, title: string, key?: string][] = [
  ["staccato", "•", "Staccato", "Staccato (Mayús+S)", "Shift+S"], ["staccatissimo", "▾", "Staccatissimo", "Staccatissimo"], ["tenuto", "–", "Tenuto", "Tenuto (Mayús+T)", "Shift+T"],
  ["accent", ">", "Acento", "Acento"], ["marcato", "^", "Marcato", "Marcato (Mayús+M)", "Shift+M"], ["portato", "–•", "Portato", "Portato (tenuto con staccato)"],
  ["mordent", "mord", "Mordente", "Mordente: nota, la de abajo, nota"], ["shorttrill", "prall", "Mordente superior", "Mordente superior (pralltriller): nota, la de arriba, nota"],
  ["turn", "grup", "Grupeto", "Grupeto: arriba, nota, abajo, nota"], ["invertedturn", "grup↺", "Grupeto invertido", "Grupeto invertido: abajo, nota, arriba, nota"],
];
// [name of the command, kind sent to the core, value stored in the event, button, label, title]
const HOLDS: [HoldKind, FermataKind | BreathKind, button: string, label: string, title: string][] = [
  ["normal", "normal", "𝄐", "Calderón", "Calderón: la nota o el silencio dura el doble al reproducir"],
  ["angled", "short", "𝄐c", "Calderón corto", "Calderón corto (angular): dura una vez y media"],
  ["square", "long", "𝄐l", "Calderón largo", "Calderón largo (cuadrado): dura el triple"],
  ["comma", "comma", "’", "Respiración", "Respiración después de la nota: la acorta un poco"],
  ["caesura", "caesura", "//", "Cesura", "Cesura después de la nota: un corte más largo"],
];
const GRACES: [GraceKind, button: string, label: string, title: string, key?: string][] = [
  ["acciaccatura", "ac", "Acciaccatura", "Acciaccatura (/): nota de adorno tachada antes de la nota", "/"],
  ["appoggiatura", "ap", "Apoyatura", "Apoyatura de corchea antes de la nota"],
  ["grace4", "♩", "Adorno de negra", "Nota de adorno de negra"],
  ["grace16", "16", "Adorno de semicorchea", "Nota de adorno de semicorchea (repite para un grupo)"],
  ["grace32", "32", "Adorno de fusa", "Nota de adorno de fusa (repite para un grupo)"],
];
const EFFECTS: [EffectKind, button: string, label: string, title: string][] = [
  ["arpeggio", "arp", "Arpegio", "Arpegio: las notas del acorde entran una tras otra, de abajo arriba"],
  ["arpeggioup", "arp↑", "Arpegio hacia arriba", "Arpegio con flecha hacia arriba"],
  ["arpeggiodown", "arp↓", "Arpegio hacia abajo", "Arpegio de arriba abajo"],
  ["tremolo1", "trem 1", "Trémolo de corcheas", "Trémolo de una barra: la nota se repite en corcheas"],
  ["tremolo2", "trem 2", "Trémolo de semicorcheas", "Trémolo de dos barras: semicorcheas"],
  ["tremolo3", "trem 3", "Trémolo de fusas", "Trémolo de tres barras: fusas"],
  ["pair1", "1‖", "Trémolo entre dos notas (corcheas)", "Alterna la nota con la siguiente, de la misma figura"],
  ["pair2", "2‖", "Trémolo entre dos notas (semicorcheas)", "Alterna la nota con la siguiente en semicorcheas"],
  ["pair3", "3‖", "Trémolo entre dos notas (fusas)", "Alterna la nota con la siguiente en fusas"],
  ["gliss", "gliss", "Glissando", "Glissando recto hasta la nota siguiente"],
  ["glisswavy", "gliss~", "Glissando ondulado", "Glissando ondulado hasta la nota siguiente"],
];
/** Whether the event under the cursor carries this sign. */
const hasEffect = (e: EventData | undefined, kind: EffectKind): boolean => {
  if (!e) return false;
  if (kind.startsWith("arpeggio")) return e.arpeggio === (kind.slice(8) || "normal");
  if (kind.startsWith("gliss")) return e.gliss === (kind === "gliss" ? "straight" : "wavy");
  const n = Number(kind.slice(-1));
  return !!e.tremolo && (kind.startsWith("pair") ? "pair" in e.tremolo && e.tremolo.pair === n : "single" in e.tremolo && e.tremolo.single === n);
};
const GUITAR_MARKS: [GuitarKind, button: string, label: string, title: string][] = [
  ["release", "↗↘", "Bend y soltar", "La cuerda sube y vuelve (pone un bending de tono completo si no lo había)"],
  ["prebend", "↑", "Pre-bend", "La cuerda se estira antes de pulsarla"],
  ["prerelease", "↑↘", "Pre-bend y soltar", "Estirada antes de pulsarla y soltada después"],
  ["vibrato", "∿", "Vibrato", "Vibrato de guitarra en las notas seleccionadas"],
  ["palmmute", "P.M.", "Palm mute", "Apagado con la palma en las notas seleccionadas"],
  ["letring", "let ring", "Let ring (dejar sonar)", "Las notas seleccionadas siguen sonando hasta el final del pasaje"],
  ["dead", "✕", "Nota muerta", "Golpe sobre la cuerda apagada, sin altura"],
  ["harmonic", "⟨12⟩", "Armónico natural", "Trastes 5, 7, 12, 19 y 24: la nota pasa a ser la que suena"],
];
const hasGuitar = (e: EventData | undefined, kind: GuitarKind): boolean => {
  const g = e?.guitar;
  if (kind === "release" || kind === "prebend" || kind === "prerelease") return typeof e?.tech === "object" && g?.bend === (kind === "prerelease" ? "prebendrelease" : kind);
  return !!(kind === "palmmute" ? g?.palm_mute : kind === "letring" ? g?.let_ring : g?.[kind]);
};
const LINES: [SpannerKind, button: string, label: string, title: string][] = [
  ["ottava8va", "8va", "Octava alta (8va)", "8va: suena una octava más alta que lo escrito"], ["ottava8vb", "8vb", "Octava baja (8vb)", "8vb: suena una octava más baja que lo escrito"],
  ["ottava15ma", "15ma", "Dos octavas altas (15ma)", "15ma: dos octavas más alto"], ["ottava15mb", "15mb", "Dos octavas bajas (15mb)", "15mb: dos octavas más bajo"],
  ["pedal", "Ped.", "Pedal", "Pedal de sostenuto del piano"], ["trill", "tr", "Trino", "Trino sobre la selección"],
  ["ritardando", "rit.", "Ritardando", "El tempo baja a lo largo de la selección y se queda así hasta la siguiente indicación"],
  ["accelerando", "accel.", "Accelerando", "El tempo sube a lo largo de la selección y se queda así hasta la siguiente indicación"],
];
const BEAMS: [BeamMode | null, string, string, string][] = [
  [null, "auto", "Viga automática", "Agrupa según el compás"],
  ["begin", "[=", "Empezar viga", "En esta nota empieza una viga nueva"],
  ["mid", "=", "Unir a la viga anterior", "Sigue la viga de la nota anterior, también entre tiempos"],
  ["none", "sin", "Sin viga", "La nota queda suelta, con su corchete"],
];
const NUMBERINGS: [Numbering, string][] = [["all", "En todos los compases"], ["system", "Al principio de cada sistema"], ["five", "Cada 5 compases"], ["ten", "Cada 10 compases"], ["hidden", "Sin números"]];
const BARLINES: [BarlineKind, string][] = [["double", "Barra doble"], ["final", "Barra final"], ["dashed", "Barra discontinua"], ["dotted", "Barra punteada"]];
const BENDS = ["", "medio tono", "un tono", "tono y medio", "dos tonos"];

/** Unit in ticks (0: straight), share of the first note of the pair, and menu label. */
const SWINGS = [
  [0, 60, "Recto (sin swing)"],
  [240, 57, "Corcheas, suave (57 %)"],
  [240, 60, "Corcheas, medio (60 %)"],
  [240, 66, "Corcheas, atresillado (66 %)"],
  [240, 72, "Corcheas, marcado (72 %)"],
  [120, 57, "Semicorcheas, suave (57 %)"],
  [120, 66, "Semicorcheas, atresillado (66 %)"],
] as const;

export function createAppCommands(ctx: AppContext, opts: RegistryOptions = {}) {
  const { ed, files, assistant, fret, text, playback, zoom, setZoom, panel, setPanel, setHelp, setMeasureDialog, setScoreDialog, setPageDialog, setStyleDialog, setChangeDialog, setGuitarDialog, midi } = ctx;
  const hasScore = () => !!ed.score();
  const guarded = (action: () => unknown) => () => files.guard(action);
  const curBend = () => {
    const t = fret.currentTech();
    return typeof t === "object" ? t.bend : 0;
  };

  const fileCommands: Command[] = [
    { id: "file.new", label: "Nuevo", title: "Nuevo (Ctrl+N)", keys: ["Ctrl+N"], run: guarded(() => files.setShowNew(true)) },
    { id: "file.open", label: "Abrir", title: "Abrir (Ctrl+O)", keys: ["Ctrl+O"], run: guarded(files.open) },
    ...Array.from({ length: RECENT_MAX }, (_, i): Command => ({
      id: `file.recent.${i}`,
      label: () => recentLabel(files.recent(), i),
      visible: () => i < files.recent().length,
      run: guarded(() => files.openPath(files.recent()[i])),
    })),
    { id: "file.recent.none", label: "Sin archivos recientes", visible: () => files.recent().length === 0, enabled: () => false, run: () => {} },
    { id: "file.recent.clear", label: "Vaciar la lista", visible: () => files.recent().length > 0, run: files.clearRecent },
    { id: "file.save", label: "Guardar", button: () => `Guardar${ed.dirty() ? " •" : ""}`, title: "Guardar (Ctrl+S)", keys: ["Ctrl+S"], run: files.save },
    { id: "file.saveAs", label: "Guardar como…", title: "Guardar en otro archivo (Ctrl+Mayús+S)", keys: ["Ctrl+Shift+S"], run: files.saveAs },
    { id: "file.import.xml", label: "Importar XML", title: "Importar MusicXML", run: guarded(() => files.importFile("xml")) },
    { id: "file.import.mscz", label: "Importar MuseScore", title: "Importar MuseScore (.mscz / .mscx)", run: guarded(() => files.importFile("mscz")) },
    { id: "file.import.midi", label: "Importar MIDI", title: "Importar MIDI", run: guarded(() => files.importFile("midi")) },
    { id: "file.import.print", label: "Importar partitura impresa", title: "Reconocer una partitura impresa (PDF o imagen) con Audiveris", run: guarded(files.startOmr) },
    { id: "file.import.audio", label: "Importar audio", title: "Transcribir un archivo de audio (wav, mp3, flac, ogg, m4a) a partitura", run: guarded(files.pickAudio) },
    { id: "file.export.mscz", label: "Exportar MuseScore", title: "Guardar como MuseScore 4 (.mscz)", run: files.exportMuseScore },
    { id: "file.export.xml", label: "Exportar XML", title: "Exportar MusicXML", run: () => files.exportAs("xml") },
    { id: "file.export.midi", label: "Exportar MIDI", title: "Exportar MIDI", run: () => files.exportAs("midi") },
    { id: "file.export.pdf", label: "Exportar PDF", title: "Exportar PDF", run: files.exportPdf },
    { id: "file.export.png", label: "Exportar PNG", title: "Una imagen por página, a 300 ppp", run: () => files.exportImages("png") },
    { id: "file.export.svg", label: "Exportar SVG", title: "Un dibujo vectorial por página", run: () => files.exportImages("svg") },
    { id: "file.export.video", label: "Exportar vídeo", title: "La partitura con un cursor que sigue la música, y el audio (MP4 o WebM). Se graba mientras suena: dura lo que la pieza", run: playback.exportVideo },
    { id: "file.export.wav", label: "Exportar audio (WAV)", title: "La pieza entera como suena, sin metrónomo", run: playback.exportAudio },
    { id: "file.print", label: "Imprimir…", title: "La partitura o la parte que está en pantalla (Ctrl+P)", keys: ["Ctrl+P"], run: files.print },
    { id: "file.parts.one", label: "La parte seleccionada", run: () => files.exportParts("one") },
    { id: "file.parts.all", label: "Todas, un PDF por parte", run: () => files.exportParts("all") },
  ];

  const editCommands: Command[] = [
    { id: "edit.undo", label: "Deshacer", button: "↶", title: "Deshacer (Ctrl+Z)", keys: ["Ctrl+Z"], run: () => ed.run(api.undo()) },
    { id: "edit.redo", label: "Rehacer", button: "↷", title: "Rehacer (Ctrl+Y)", keys: ["Ctrl+Y", "Ctrl+Shift+Z"], run: () => ed.run(api.redo()) },
    { id: "edit.cut", label: "Cortar", keys: ["Ctrl+X"], run: ed.cut },
    { id: "edit.copy", label: "Copiar", keys: ["Ctrl+C"], run: ed.copy },
    { id: "edit.paste", label: "Pegar", title: "Pega en la posición del cursor, sobrescribiendo (Ctrl+V)", keys: ["Ctrl+V"], run: ed.paste },
    { id: "edit.repeat", label: "Repetir selección", title: "Copia la selección justo detrás (R)", keys: ["R"], run: ed.repeatSelection },
    { id: "edit.delete", label: "Borrar", title: "Supr", keys: ["Delete"], run: ed.deleteAtCursor },
    { id: "edit.deleteBack", label: "Borrar y retroceder", keys: ["Backspace"], run: ed.deleteBackwards },
    { id: "edit.next", label: "Nota siguiente", keys: ["ArrowRight"], run: () => ed.moveWithSelection(1, false) },
    { id: "edit.previous", label: "Nota anterior", keys: ["ArrowLeft"], run: () => ed.moveWithSelection(-1, false) },
    { id: "edit.selectNext", label: "Seleccionar hasta la siguiente", keys: ["Shift+ArrowRight"], run: () => ed.moveWithSelection(1, true) },
    { id: "edit.selectPrevious", label: "Seleccionar hasta la anterior", keys: ["Shift+ArrowLeft"], run: () => ed.moveWithSelection(-1, true) },
    { id: "select.all", label: "Seleccionar todo", keys: ["Ctrl+A"], run: ed.selectAll },
    { id: "select.measure", label: "Seleccionar compás (doble clic)", run: () => ed.selectMeasure() },
    { id: "select.staffUp", label: "Extender al pentagrama superior", keys: ["Shift+ArrowUp"], run: () => ed.extendStaff(-1) },
    { id: "select.staffDown", label: "Extender al pentagrama inferior", keys: ["Shift+ArrowDown"], run: () => ed.extendStaff(1) },
    { id: "select.toStart", label: "Extender hasta el principio", keys: ["Shift+Home"], run: () => ed.extendToEnd(true) },
    { id: "select.toEnd", label: "Extender hasta el final", keys: ["Shift+End"], run: () => ed.extendToEnd(false) },
    { id: "select.none", label: "Quitar la selección", run: ed.clearSelection },
    { id: "edit.semitoneUp", label: "Semitono ↑", title: "↑", keys: ["ArrowUp"], run: () => ed.transpose(1) },
    { id: "edit.semitoneDown", label: "Semitono ↓", title: "↓", keys: ["ArrowDown"], run: () => ed.transpose(-1) },
    { id: "edit.octaveUp", label: "Octava ↑", keys: ["Ctrl+ArrowUp"], run: () => ed.transpose(12) },
    { id: "edit.octaveDown", label: "Octava ↓", keys: ["Ctrl+ArrowDown"], run: () => ed.transpose(-12) },
    { id: "edit.scope.all", label: "Toda la pieza", checked: () => ed.transposeScope() === "all", run: () => ed.setTransposeScope("all") },
    { id: "edit.scope.from", label: "Desde el compás del cursor", checked: () => ed.transposeScope() === "from", run: () => ed.setTransposeScope("from") },
    ...TRANSPOSITIONS.map(([semi, label]): Command => ({ id: `edit.transpose.${semi}`, label, run: () => ed.transposeRange(semi) })),
    { id: "edit.addMeasures", label: "+ 4 compases", run: () => ed.run(api.addMeasures(4)) },
    { id: "measure.insert", label: "Insertar compás antes", title: "Compás vacío antes del seleccionado (Insert)", keys: ["Insert"], run: () => ed.insertMeasure(false) },
    { id: "measure.insertAfter", label: "Insertar compás después", run: () => ed.insertMeasure(true) },
    { id: "measure.append", label: "Añadir un compás al final", keys: ["Ctrl+B"], run: () => ed.run(api.addMeasures(1)) },
    { id: "measure.delete", label: "Eliminar compases seleccionados", title: "Elimina los compases de la selección en todos los instrumentos (Ctrl+Supr)", keys: ["Ctrl+Delete"], run: ed.deleteMeasures },
  ];

  const viewCommands: Command[] = [
    { id: "view.zoomOut", label: "Alejar", button: "−", run: () => setZoom(Math.max(50, zoom() - 10)) },
    { id: "view.zoomIn", label: "Acercar", button: "+", run: () => setZoom(Math.min(200, zoom() + 10)) },
    { id: "view.zoomReset", label: "Tamaño normal (100 %)", run: () => setZoom(100) },
    ...([["palettes", "Paletas", "F9"], ["properties", "Propiedades", "F6"], ["instruments", "Instrumentos y mezclador", "F7"], ["assistant", "Asistente", "F8"]] as const).map(([id, label, key]): Command => ({ id: `view.${id}`, label, keys: [key], checked: () => panel() === id, run: () => setPanel(panel() === id ? null : id) })),
    { id: "app.preferences", label: "Preferencias…", title: "Tema de colores y atajos de teclado", keys: ["Ctrl+,"], run: () => setHelp("preferences") },
    { id: "help.shortcuts", label: "Atajos de teclado", keys: ["F1"], run: () => setHelp("shortcuts") },
    { id: "help.about", label: "Acerca de NovaScore", run: () => setHelp("about") },
    { id: "sound.soundfont", label: "Elegir SoundFont…", title: "Un archivo .sf2, .sf3 o .dls para reproducir; lo que no tenga suena con el incluido", run: async () => { const path = await open({ multiple: false, filters: [{ name: "SoundFont", extensions: ["sf2", "sf3", "sfogg", "dls"] }] }); if (typeof path === "string") await playback.setSoundfont(path); } },
    { id: "sound.soundfontDefault", label: "Volver al SoundFont incluido", enabled: () => !!playback.soundfont(), run: () => playback.setSoundfont(null) },
    { id: "play.rewind", label: "Ir al principio", title: "Ir al principio (Inicio)", keys: ["Home"], run: async () => { if (playback.isPlaying()) await playback.toggle(); ed.setCursor({ ...ed.cursor(), m: 0, start: 0 }); } },
    { id: "play.toggle", label: () => (playback.isPlaying() ? "■ Parar" : "▶ Reproducir"), title: "Reproducir (Espacio)", keys: ["Space"], checked: playback.isPlaying, run: playback.toggle },
    { id: "play.loop", label: "Repetir en bucle", button: "Bucle", title: "Repite los compases seleccionados o, sin selección, desde el cursor hasta el final", checked: playback.loop, run: playback.toggleLoop },
    { id: "play.metronome", label: "Metrónomo", title: "Marca los pulsos al reproducir", checked: playback.metronome, run: playback.toggleMetronome },
    { id: "play.countIn", label: "Cuenta previa", button: "Cuenta", title: "Un compás de pulsos antes de empezar", checked: playback.countIn, run: playback.toggleCountIn },
    ...SPEEDS.map((n): Command => ({ id: `play.speed.${n}`, label: `${n} %`, checked: () => playback.speed() === n, run: () => playback.setSpeed(n) })),
  ];

  const noteCommands: Command[] = [
    { id: "note.input", label: "Entrada de notas", button: "✎ Entrada de notas", title: "Modo entrada (N)", checked: ed.inputMode, run: ed.toggleInputMode },
    // the N key also writes the help of the mode in the status bar
    { id: "note.inputKey", label: "Entrada de notas (con ayuda)", keys: ["N"], run: ed.toggleInputModeByKey },
    { id: "note.leaveInput", label: "Salir de la entrada de notas", keys: ["Escape"], run: () => { ed.setInputMode(false); ed.clearSelection(); } },
    ...Object.keys(BASE).map(Number).map((d): Command => ({ id: `note.duration.${d}`, label: DUR_NAMES[d], button: DUR_LABEL[d], title: `${DUR_NAMES[d]} (${d})`, keys: [String(d)], checked: () => ed.dur() === d, run: () => ed.chooseDuration(d, fret.fretMode()) })),
    { id: "note.dot", label: "Puntillo", button: "·", title: "Puntillo (.)", keys: ["."], checked: () => ed.dots() === 1, run: () => ed.chooseDots(1, fret.fretMode()) },
    { id: "note.doubleDot", label: "Doble puntillo", button: "··", title: "Doble puntillo", checked: () => ed.dots() === 2, run: () => ed.chooseDots(2, fret.fretMode()) },
    { id: "note.doubleSharp", label: "Doble sostenido", button: "𝄪", title: "Doble sostenido", checked: () => ed.pendingAlter() === 2, run: () => ed.toggleAlter(2) },
    { id: "note.sharp", label: "Sostenido", button: "♯", title: "Sostenido (+)", keys: ["+", "="], checked: () => ed.pendingAlter() === 1, run: () => ed.toggleAlter(1) },
    { id: "note.natural", label: "Becuadro", button: "♮", title: "Becuadro", checked: () => ed.pendingAlter() === 0, run: () => ed.toggleAlter(0) },
    { id: "note.flat", label: "Bemol", button: "♭", title: "Bemol (−)", keys: ["-"], checked: () => ed.pendingAlter() === -1, run: () => ed.toggleAlter(-1) },
    { id: "note.doubleFlat", label: "Doble bemol", button: "𝄫", title: "Doble bemol", checked: () => ed.pendingAlter() === -2, run: () => ed.toggleAlter(-2) },
    { id: "note.enharmonic", label: "Cambiar enarmonía", title: "Otra forma de escribir el mismo sonido (J)", keys: ["J"], run: ed.enharmonic },
    { id: "note.chordUp", label: "Nota superior del acorde", keys: ["Alt+ArrowUp"], run: () => ed.stepInChord(1) },
    { id: "note.chordDown", label: "Nota inferior del acorde", keys: ["Alt+ArrowDown"], run: () => ed.stepInChord(-1) },
    { id: "note.rest", label: "Silencio", title: "Silencio (0)", keys: ["0"], run: ed.enterRest },
    ...Object.entries(LETTER_STEP).flatMap(([letter, step]): Command[] => [
      { id: `note.enter.${letter}`, label: `Escribir ${letter.toUpperCase()}`, keys: [letter.toUpperCase()], run: () => ed.enterLetter(letter) },
      { id: `note.chord.${letter}`, label: `Añadir ${letter.toUpperCase()} al acorde`, keys: [`Shift+${letter.toUpperCase()}`], run: () => ed.addToChord(step) },
    ]),
    ...DRUMS.map((d): Command => ({ id: `drum.${d.midi}`, label: d.name, title: `${d.name}${d.key ? ` (${d.key.toUpperCase()})` : ""}`, enabled: () => !!part()?.percussion, run: () => ed.enterDrum(d.midi) })),
    { id: "note.tie", label: "Ligadura de prolongación", button: "Ligadura", title: "Ligadura de prolongación (T)", keys: ["T"], run: ed.toggleTie },
    ...[0, 1, 2, 3].map((v): Command => ({ id: `note.voice.${v + 1}`, label: `Voz ${v + 1}`, button: String(v + 1), title: `Voz ${v + 1} (Ctrl+Alt+${v + 1})`, keys: [`Ctrl+Alt+${v + 1}`], checked: () => ed.cursor().voice === v, run: () => ed.setVoice(v) })),
    ...TUPLETS.map(([a, n, name, key]): Command => ({ id: `note.tuplet.${a}-${n}`, label: `${name} ${a}:${n}`, keys: key ? [key] : undefined, run: () => ed.makeTuplet(a, n) })),
    { id: "note.tuplet.clear", label: "Quitar tuplet", keys: ["Ctrl+0"], run: ed.clearTuplet },
  ];

  const markCommands: Command[] = [
    { id: "mark.slur", label: "Ligadura de expresión", button: "⌒ Expresión", title: "Ligadura de expresión sobre la selección (S). Mayús+flechas selecciona varias notas", keys: ["S"], run: () => ed.addSpanner("slur") },
    { id: "mark.crescendo", label: "Crescendo", button: "< Cresc.", title: "Crescendo (<)", keys: ["<"], run: () => ed.addSpanner("crescendo") },
    { id: "mark.decrescendo", label: "Diminuendo", button: "> Dim.", title: "Decrescendo (>)", keys: [">"], run: () => ed.addSpanner("decrescendo") },
    { id: "mark.remove", label: "Quitar expresión", title: "Quitar ligaduras de expresión y reguladores de la selección", run: ed.removeSpanners },
    ...[...DYNAMICS].map((d): Command => ({ id: `mark.dynamic.${d}`, label: d, title: `Dinámica ${d} en la nota seleccionada`, checked: () => ed.cursorEvent()?.dynamic === d, run: () => ed.setDynamic(d) })),
    ...ARTICULATIONS.map(([kind, button, label, title, key]): Command => ({ id: `mark.artic.${kind}`, label, button, title, keys: key ? [key] : undefined, run: () => ed.toggleArtic(kind) })),
    ...HOLDS.map(([kind, stored, button, label, title]): Command => ({ id: `mark.hold.${kind}`, label, button, title, checked: () => ed.cursorEvent()?.fermata === stored || ed.cursorEvent()?.breath === stored, run: () => ed.toggleHold(kind) })),
    ...GRACES.map(([kind, button, label, title, key]): Command => ({ id: `grace.${kind}`, label, button, title, keys: key ? [key] : undefined, run: () => ed.addGrace(kind) })),
    { id: "grace.slur", label: "Ligadura del adorno", button: "⌒ad", title: "Pone o quita la ligadura entre las notas de adorno y la nota", checked: () => !!ed.cursorEvent()?.grace?.some((x) => x.slur), run: ed.toggleGraceSlur },
    { id: "grace.previous", label: "Adorno anterior", keys: ["Alt+ArrowLeft"], run: () => ed.stepGrace(-1) },
    { id: "grace.next", label: "Adorno siguiente", keys: ["Alt+ArrowRight"], run: () => ed.stepGrace(1) },
    ...EFFECTS.map(([kind, button, label, title]): Command => ({ id: `fx.${kind}`, label, button, title, checked: () => hasEffect(ed.cursorEvent(), kind), run: () => ed.toggleEffect(kind) })),
    ...LINES.map(([kind, button, label, title]): Command => ({ id: `mark.line.${kind}`, label, button, title, run: () => ed.addSpanner(kind) })),
    { id: "mark.repeatStart", label: "Repetición al inicio", button: "|:", title: "Signo de repetición al inicio del compás seleccionado", run: () => ed.toggleRepeat(true) },
    { id: "mark.repeatEnd", label: "Repetición al final", button: ":|", title: "Signo de repetición al final del compás seleccionado", run: () => ed.toggleRepeat(false) },
    { id: "mark.volta1", label: "Primera casilla", button: "1.", title: "Primera casilla sobre los compases seleccionados", run: () => ed.addVolta(1) },
    { id: "mark.volta2", label: "Segunda casilla", button: "2.", title: "Segunda casilla sobre los compases seleccionados", run: () => ed.addVolta(2) },
    { id: "mark.segno", label: "Segno", button: "𝄋", title: "Segno al inicio del compás seleccionado (destino de D.S.)", run: () => ed.toggleMarker("Segno") },
    { id: "mark.coda", label: "Coda", button: "𝄌", title: "Coda al inicio del compás seleccionado (destino de «al Coda»)", run: () => ed.toggleMarker("Coda") },
    { id: "mark.toCoda", label: "To Coda", title: "«To Coda» al final del compás seleccionado", run: () => ed.toggleMarker("ToCoda") },
    { id: "mark.fine", label: "Fine", title: "Fine al final del compás seleccionado", run: () => ed.toggleMarker("Fine") },
    ...(Object.keys(JUMP_TEXT) as Jump[]).map((j): Command => ({ id: `mark.jump.${j}`, label: JUMP_TEXT[j], run: () => ed.setJump(j) })),
    { id: "text.staff", label: "Texto de pentagrama", keys: ["Ctrl+T"], run: () => text.openTextEditor("staff") },
    { id: "text.system", label: "Texto de sistema", title: "Texto sobre todo el sistema, desde la nota seleccionada", keys: ["Ctrl+Shift+T"], run: () => text.openTextEditor("system") },
    { id: "text.expression", label: "Texto de expresión", title: "En cursiva bajo el pentagrama", keys: ["Ctrl+E"], run: () => text.openTextEditor("expression") },
    { id: "text.rehearsal", label: "Marca de ensayo", title: "Letra o texto recuadrado al inicio del compás seleccionado", keys: ["Ctrl+M"], run: () => text.openTextEditor("rehearsal") },
    ...NUMBERINGS.map(([kind, label]): Command => ({ id: `numbers.${kind}`, label, checked: () => hasScore() && (ed.score()!.numbering ?? "all") === kind, run: () => ed.run(api.setNumbering(kind)) })),
    ...(["up", "down"] as const).map((d): Command => ({ id: `stem.${d}`, label: d === "up" ? "Plica hacia arriba" : "Plica hacia abajo", button: d === "up" ? "↑" : "↓", checked: () => ed.cursorEvent()?.stem === d, run: () => ed.setStem(d) })),
    { id: "stem.auto", label: "Plica automática", button: "auto", checked: () => !!ed.cursorEvent() && !ed.cursorEvent()!.stem, run: () => ed.setStem(null) },
    ...([["up", "Pasar al pentagrama de arriba", "↥", "Ctrl+Shift+ArrowUp"], ["down", "Pasar al pentagrama de abajo", "↧", "Ctrl+Shift+ArrowDown"]] as const).map(([dir, label, button, key]): Command => ({ id: `staff.${dir}`, label, button, title: `${label} (notación cruzada entre pentagramas de un instrumento)`, keys: [key], run: () => ed.moveStaff(dir === "up") })),
    { id: "stem.flip", label: "Invertir plica", button: "↕", keys: ["X"], run: () => ed.setStem("flip", document.querySelector("[data-cursor-stem]")?.getAttribute("data-cursor-stem") === "up") },
    ...BEAMS.map(([mode, button, label, title]): Command => ({ id: `beam.${mode ?? "auto"}`, label, button, title, checked: () => !!ed.cursorEvent() && (ed.cursorEvent()!.beam ?? null) === mode, run: () => ed.setBeam(mode) })),
    { id: "text.lyrics", label: "Letra", keys: ["L"], run: () => text.startLyrics() },
    { id: "text.figured", label: "Bajo cifrado", title: "Cifras bajo la nota del bajo (6, #4, b…) (Ctrl+G)", keys: ["Ctrl+G"], run: () => text.openFigureEditor() },
    { id: "text.fingering", label: "Digitación", title: "Dedo de cada nota (1 a 5; p i m a en la guitarra) (Ctrl+Mayús+F)", keys: ["Ctrl+Shift+F"], run: () => text.openFingerEditor() },
    { id: "text.diagram", label: "Diagrama de acorde", title: "Dibujo del mástil con la digitación del acorde (guitarra); «auto» la calcula del símbolo de acorde", keys: ["Shift+K"], run: () => text.openDiagramEditor(ed.cursor().m, ed.cursor().start) },
    { id: "text.chord", label: "Símbolo de acorde", keys: ["K"], run: () => text.openChordEditor(ed.cursor().m, ed.cursor().start) },
  ];

  const tabCommands: Command[] = [
    { id: "tab.fret", label: "Entrada por traste", button: () => `Traste${fret.fretMode() ? ` · cuerda ${fret.fretString()}` : ""}`, title: "Entrada por traste (F2): ↑↓ elige la cuerda, 0–9 escribe el traste, [ ] duración, R silencio", keys: ["F2"], checked: fret.fretMode, run: fret.toggle },
    {
      id: "tab.setup", label: "Afinación y cejilla…", button: "Cejilla…", title: "Afinación de las cuerdas y cejilla del instrumento del cursor",
      enabled: () => {
        const s = ed.score();
        const p = s?.parts[ed.cursor().part];
        return !!p && !p.percussion && instruments(s!).some((r) => r.length === 1 && r[0] === ed.cursor().part);
      },
      run: () => setGuitarDialog(true),
    },
    { id: "tab.hammer", label: "Ligado (H/P)", button: "H/P", title: "Ligado: martillo (H) si la siguiente nota es más aguda, tirón (P) si es más grave", enabled: () => !!fret.tuning(), checked: () => !!fret.tuning() && fret.currentTech() === "hammer", run: () => fret.setTech("hammer") },
    { id: "tab.slide", label: "Deslizamiento", button: "Desliz.", title: "Deslizamiento hasta la siguiente nota", enabled: () => !!fret.tuning(), checked: () => !!fret.tuning() && fret.currentTech() === "slide", run: () => fret.setTech("slide") },
    ...GUITAR_MARKS.map(([kind, button, label, title]): Command => ({
      id: `tab.${kind}`, label, button, title, enabled: () => !!fret.tuning(),
      checked: () => !!fret.tuning() && hasGuitar(ed.cursorEvent(), kind), run: () => ed.toggleGuitar(kind),
    })),
    ...[1, 2, 3, 4].map((n): Command => ({ id: `tab.bend.${n}`, label: `Bending de ${BENDS[n]}`, button: `${["", "½", "1", "1½", "2"][n]}↗`, title: `Bending de ${BENDS[n]}`, enabled: () => !!fret.tuning(), checked: () => !!fret.tuning() && curBend() === n, run: () => fret.setTech({ bend: n }) })),
  ];

  /** What the palettes apply from the cursor on, or to the instrument under it. */
  const part = () => ed.score()?.parts[ed.cursor().part];
  /** The clef change of the cursor's part and measure, chosen like the tempo one. */
  const clefHere = () => {
    const { m, start } = ed.cursor();
    const here = (part()?.clef_changes ?? []).filter((c) => c.measure === m);
    return [...here].reverse().find((c) => c.tick <= start) ?? here[0];
  };
  /** The tempo change of the cursor's measure: the one at the cursor, else the closest before it, else the first. */
  const tempoHere = () => {
    const { m, start } = ed.cursor();
    const here = (ed.score()?.tempo_changes ?? []).filter((c) => c.measure === m);
    return [...here].reverse().find((c) => c.tick <= start) ?? here[0];
  };
  const scoreCommands: Command[] = [
    ...Array.from({ length: MIDI_MAX }, (_, i): Command => ({
      id: `midi.device.${i}`,
      label: () => midi.devices()[i] ?? "",
      visible: () => i < midi.devices().length,
      checked: () => midi.current() === midi.devices()[i],
      run: () => midi.select(midi.devices()[i]),
    })),
    { id: "midi.none", label: "No hay dispositivos MIDI", visible: () => midi.devices().length === 0, enabled: () => false, run: () => {} },
    { id: "midi.off", label: "Desactivada", visible: () => midi.devices().length > 0, checked: () => midi.current() === null, run: () => midi.select(null) },
    { id: "midi.refresh", label: "Buscar dispositivos", run: () => midi.refresh(true) },
    { id: "midiout.internal", label: "Sonido interno", checked: () => midi.output() === null, run: () => midi.selectOutput(null) },
    ...Array.from({ length: MIDI_MAX }, (_, i): Command => ({
      id: `midiout.device.${i}`,
      label: () => midi.outputs()[i] ?? "",
      visible: () => i < midi.outputs().length,
      checked: () => midi.output() === midi.outputs()[i],
      run: () => midi.selectOutput(midi.outputs()[i]),
    })),
    { id: "midiout.refresh", label: "Buscar dispositivos", run: () => midi.refreshOutputs(true) },
    { id: "file.page", label: "Configuración de página…", title: "Papel, márgenes y tamaño del pentagrama", button: "Página", run: () => setPageDialog(true) },
    { id: "file.style", label: "Estilo de la partitura…", title: "Fuente y tamaño de los textos, encabezado y pie; cargar o guardar un .mss", run: () => setStyleDialog(true) },
    {
      id: "text.frame", label: "Marco de texto antes del compás", title: "Un espacio con texto entre dos sistemas",
      run: async () => {
        if (await ed.insertFrame()) setPanel("properties");
      },
    },
    {
      id: "instrument.change", label: "Cambio de instrumento…", title: "El intérprete toma otro instrumento desde el compás del cursor",
      enabled: () => hasScore() && ed.cursor().m > 0 && !ed.score()!.parts[ed.cursor().part]?.percussion && !ed.score()!.parts[ed.cursor().part]?.tuning,
      run: () => setChangeDialog(true),
    },
    ...([
      ["concert", "Altura de concierto", "Los instrumentos transpositores como suenan, no como se leen", "concert_pitch"],
      ["hideEmpty", "Ocultar pentagramas vacíos", "En cada sistema, fuera los instrumentos que solo tienen silencios", "hide_empty"],
      ["hideFirst", "Ocultarlos también en el primer sistema", "Si no, el primer sistema muestra todos los instrumentos", "hide_in_first"],
    ] as const).map(([id, label, title, field]): Command => ({
      id: `view.${id}`, label, title, checked: () => hasScore() && !!ed.score()![field],
      enabled: () => field !== "hide_in_first" || (hasScore() && !!ed.score()!.hide_empty),
      run: () => {
        const s = ed.score()!;
        const flags = { concert_pitch: !!s.concert_pitch, hide_empty: !!s.hide_empty, hide_in_first: !!s.hide_in_first };
        flags[field] = !flags[field];
        return ed.run(api.setView(flags.concert_pitch, flags.hide_empty, flags.hide_in_first));
      },
    })),
    {
      id: "view.mensural", label: "Notación mensural", title: "Dibuja el instrumento del cursor en notación mensural blanca (cabezas de rombo, claves y signos de compás mensurales); la música es la misma",
      checked: () => hasScore() && !!ed.score()!.parts[ed.cursor().part]?.mensural,
      enabled: () => hasScore() && !ed.score()!.parts[ed.cursor().part]?.percussion,
      run: () => ed.run(api.updatePart(ed.cursor().part, { mensural: !ed.score()!.parts[ed.cursor().part]?.mensural })),
    },
    { id: "view.pages", label: "Vista de página", title: "Las páginas como se imprimen (si no, los sistemas seguidos)", checked: () => ed.pageView(), run: () => ed.setPageView(!ed.pageView()) },
    ...([["system", "Salto de sistema", "↵", "Enter", "El sistema termina en el compás seleccionado (otra vez lo quita)"], ["page", "Salto de página", "⤓", "Ctrl+Enter", "La página termina en el compás seleccionado (otra vez lo quita)"]] as const).map(
      ([kind, label, button, key, title]): Command => ({ id: `layout.${kind}Break`, label, button, title, keys: [key], checked: () => hasScore() && ed.viewed()!.parts[0]?.measures[ed.cursor().m]?.layout_break === kind, run: () => ed.run(api.toggleBreak(ed.cursor().m, kind, ed.viewPart())) }),
    ),
    { id: "file.properties", label: "Propiedades de la partitura…", title: "Título, subtítulo, compositor, letrista y derechos (o doble clic sobre el título)", run: () => setScoreDialog(true) },
    { id: "measure.properties", label: "Propiedades del compás…", title: "Duración del compás seleccionado: anacrusa o compás irregular", run: () => setMeasureDialog(true) },
    ...BARLINES.map(([kind, name]): Command => {
      const on = () => hasScore() && !!ed.score()!.barlines?.some((b) => b.measure === ed.cursor().m && b.kind === kind);
      return { id: `barline.${kind}`, label: name, title: `${name} al final del compás seleccionado (otra vez la quita)`, checked: on, run: () => ed.run(api.setBarline(ed.cursor().m, on() ? null : kind)) };
    }),
    ...KEY_NAMES.map((name, i): Command => ({ id: `key.set.${i - 7}`, label: name, title: `Armadura de ${name} desde el compás seleccionado hasta el siguiente cambio (las notas no se mueven)`, checked: () => hasScore() && keyAt(ed.score()!, ed.cursor().m) === i - 7, run: () => ed.run(api.setKey(ed.cursor().m, i - 7)) })),
    ...TIME_SIGS.map((t): Command => {
      const [num, den] = t.split("/").map(Number);
      return { id: `time.set.${t}`, label: t, title: `Compás de ${t} desde el seleccionado hasta el siguiente cambio (si hay notas con otra duración se vacían)`, checked: () => hasScore() && timeAt(ed.score()!, ed.cursor().m).num === num && timeAt(ed.score()!, ed.cursor().m).den === den, run: () => ed.run(api.setTime(ed.cursor().m, num, den)) };
    }),
    ...([[60, "Lento"], [80, "Andante"], [100, "Moderato"], [120, "Allegro"], [144, "Vivace"], [176, "Presto"]] as const).map(([bpm, name]): Command => ({ id: `tempo.set.${bpm}`, label: `${name} ♩ = ${bpm}`, title: `${bpm} negras por minuto desde la nota seleccionada hasta el siguiente cambio`, checked: () => hasScore() && tempoMarkAt(ed.score()!, ed.cursor().m, ed.cursor().start).bpm === bpm, run: () => ed.run(api.setTempoAt(ed.cursor().m, ed.cursor().start, bpm)) })),
    ...SWINGS.map(([unit, ratio, label]): Command => ({ id: `swing.${unit}.${ratio}`, label, title: "Desde el compás seleccionado hasta el siguiente cambio de swing. Solo cambia cómo suena", checked: () => hasScore() && swingAt(ed.score()!, ed.cursor().m).unit === unit && (!unit || swingAt(ed.score()!, ed.cursor().m).ratio === ratio), run: () => ed.run(api.setSwing(ed.cursor().m, unit, ratio)) })),
    { id: "tempo.remove", label: "Quitar cambio de tempo", title: "Quita el cambio de tempo del compás seleccionado", enabled: () => !!tempoHere(), run: () => { const c = tempoHere(); if (c) return ed.run(api.removeTempo(c.measure, c.tick)); } },
    ...([["treble", "Clave de sol"], ["bass", "Clave de fa"], ["alto", "Clave de do (contralto)"], ["tenor", "Clave de do (tenor)"]] as const).map(([clef, name]): Command => ({ id: `clef.set.${clef}`, label: name, title: `${name} desde la nota seleccionada hasta el siguiente cambio, solo en este instrumento (las notas no se mueven)`, enabled: () => !!part() && !part()!.percussion, checked: () => !!part() && clefAt(part()!, ed.cursor().m, ed.cursor().start) === clef, run: () => ed.run(api.setClefAt(ed.cursor().part, ed.cursor().m, ed.cursor().start, clef)) })),
    { id: "clef.remove", label: "Quitar cambio de clave", title: "Quita el cambio de clave del compás seleccionado en este instrumento", enabled: () => !!clefHere(), run: () => { const c = clefHere(); if (c) return ed.run(api.removeClef(ed.cursor().part, c.measure, c.tick)); } },
  ];

  const assistantCommands: Command[] = [
    { id: "chords.toggle", label: () => (ed.score()?.chords?.length ? "Quitar acordes" : "Detectar acordes"), title: "Detectar el cifrado de acordes a partir de las notas (borrador); si ya hay, lo quita", run: assistant.toggleChords },
    { id: "chords.refresh", label: "Actualizar acordes", title: "Vuelve a detectar los acordes con las notas actuales; los que fijaste a mano (o leíste de un archivo) se conservan", enabled: () => hasScore() && !!ed.score()!.chords?.length, run: assistant.refreshChords },
    ...(["bass", "blocks", "arpeggio"] as const).map((style, i): Command => ({ id: `assist.accompaniment.${style}`, label: ["Bajo (fundamentales)", "Acordes sostenidos", "Arpegio en corcheas"][i], run: () => assistant.accompaniment(style) })),
    ...CONTINUATIONS.map(([id, label, phrase, steps, kind]): Command => ({ id: `assist.continue.${id}`, label, run: () => assistant.continuePhrase(phrase, steps, kind ?? "degrees") })),
    ...HARMONIES.map(([id, label, minor, progression]): Command => ({ id: `assist.harmonize.${id}`, label, run: () => assistant.harmonize(minor, progression) })),
    ...[1, 2, 4].map((n): Command => ({ id: `assist.perBar.${n}`, label: n === 4 ? "1 acorde/pulso" : n === 2 ? "2 acordes/compás" : "1 acorde/compás", checked: () => assistant.chordsPerBar() === n, run: () => assistant.setChordsPerBar(n) })),
    { id: "assist.sevenths", label: "Con séptimas", checked: assistant.sevenths, run: () => assistant.setSevenths(!assistant.sevenths()) },
    { id: "assist.inversions", label: "Inversiones", checked: assistant.inversions, run: () => assistant.setInversions(!assistant.inversions()) },
    { id: "assist.secondary", label: "Dom. secundarias", checked: assistant.secondary, run: () => assistant.setSecondary(!assistant.secondary()) },
    { id: "assist.another", label: "Otra armonización", title: "Otra armonización válida de la misma melodía con las mismas opciones (la propuesta 1 es la mejor que se encontró; el primer y el último acorde no cambian). Repite para ver más; Ctrl+Z vuelve a la anterior", enabled: assistant.canTryAnother, run: assistant.anotherHarmonization },
    { id: "assist.review", label: "Revisar", title: "Busca notas fuera de la tesitura del instrumento, voces cruzadas, quintas u octavas paralelas o directas y saltos melódicos de más de una octava", run: assistant.review },
  ];

  return createRegistry([...fileCommands, ...editCommands, ...viewCommands, ...noteCommands, ...markCommands, ...scoreCommands, ...tabCommands, ...assistantCommands], opts);
}
