/** Instruments offered in the UI (General MIDI programs, 0-based), by family, and the ensembles a score can start with. */
import type { GroupKind } from "./types";

type ClefName = "treble" | "bass" | "alto" | "tenor";

export interface Instrument {
  name: string;
  family: string;
  program: number;
  clef: ClefName;
  /** Clef of every staff, for instruments written on more than one. */
  staves?: ClefName[];
  /** Drum staff (MIDI channel 10). */
  percussion?: boolean;
  /** Transposing instrument: sounding = written + interval (MuseScore's sign). */
  transpose?: { diatonic: number; chromatic: number };
  /** Open strings: the part is also shown as a tablature. */
  tuning?: number[];
}

type Extra = Partial<Pick<Instrument, "staves" | "percussion" | "transpose" | "tuning">>;
const family = (name: string, list: [string, number, ClefName, Extra?][]): Instrument[] => list.map(([n, program, clef, extra]) => ({ name: n, family: name, program, clef, ...extra }));
const tr = (diatonic: number, chromatic: number): Extra => ({ transpose: { diatonic, chromatic } });
const octaveBelow = tr(-7, -12);
const octaveAbove = tr(7, 12);
const grand: Extra = { staves: ["treble", "bass"] };
const guitar: Extra = { ...octaveBelow, tuning: [40, 45, 50, 55, 59, 64] };

export const INSTRUMENTS: Instrument[] = [
  ...family("Maderas", [
    ["Flautín", 72, "treble", octaveAbove], ["Flauta", 73, "treble"], ["Flauta contralto en Sol", 73, "treble", tr(-3, -5)], ["Flauta dulce", 74, "treble"],
    ["Flauta dulce soprano", 74, "treble", octaveAbove], ["Flauta de pan", 75, "treble"], ["Ocarina", 79, "treble"], ["Oboe", 68, "treble"], ["Oboe de amor", 68, "treble", tr(-2, -3)],
    ["Corno inglés", 69, "treble", tr(-4, -7)], ["Clarinete en Si♭", 71, "treble", tr(-1, -2)], ["Clarinete en La", 71, "treble", tr(-2, -3)], ["Clarinete en Mi♭", 71, "treble", tr(2, 3)],
    ["Clarinete bajo", 71, "treble", tr(-8, -14)], ["Fagot", 70, "bass"], ["Contrafagot", 70, "bass", octaveBelow], ["Saxo soprano", 64, "treble", tr(-1, -2)], ["Saxo alto", 65, "treble", tr(-5, -9)],
    ["Saxo tenor", 66, "treble", tr(-8, -14)], ["Saxo barítono", 67, "treble", tr(-12, -21)], ["Armónica", 22, "treble"], ["Gaita", 109, "treble"],
  ]),
  ...family("Metales", [
    ["Trompa en Fa", 60, "treble", tr(-4, -7)], ["Trompeta en Si♭", 56, "treble", tr(-1, -2)], ["Trompeta en Do", 56, "treble"], ["Corneta en Si♭", 56, "treble", tr(-1, -2)],
    ["Fliscorno", 56, "treble", tr(-1, -2)], ["Trombón", 57, "bass"], ["Trombón contralto", 57, "alto"], ["Trombón bajo", 57, "bass"], ["Bombardino", 58, "bass"], ["Tuba", 58, "bass"],
  ]),
  ...family("Percusión", [
    ["Batería / percusión", 0, "treble", { percussion: true }], ["Timbales", 47, "bass"], ["Glockenspiel", 9, "treble", tr(14, 24)], ["Xilófono", 13, "treble", octaveAbove],
    ["Vibráfono", 11, "treble"], ["Marimba", 12, "treble"], ["Campanas tubulares", 14, "treble"], ["Celesta", 8, "treble", { ...grand, ...octaveAbove }],
  ]),
  ...family("Teclado", [
    ["Piano", 0, "treble", grand], ["Piano eléctrico", 4, "treble", grand], ["Clavecín", 6, "treble", grand], ["Clavinet", 7, "treble", grand], ["Órgano", 19, "treble", grand],
    ["Órgano electrónico", 16, "treble", grand], ["Armonio", 20, "treble", grand], ["Acordeón", 21, "treble", grand], ["Bandoneón", 23, "treble", grand], ["Sintetizador (solista)", 80, "treble"],
    ["Sintetizador (colchón)", 88, "treble", grand],
  ]),
  ...family("Cuerda pulsada", [
    ["Arpa", 46, "treble", grand], ["Guitarra de nailon", 24, "treble", guitar], ["Guitarra de acero", 25, "treble", guitar], ["Guitarra eléctrica (jazz)", 26, "treble", guitar],
    ["Guitarra eléctrica (limpia)", 27, "treble", guitar], ["Guitarra eléctrica (distorsión)", 30, "treble", guitar], ["Bajo eléctrico", 33, "bass", { ...octaveBelow, tuning: [28, 33, 38, 43] }],
    ["Bajo acústico", 32, "bass", { ...octaveBelow, tuning: [28, 33, 38, 43] }], ["Ukelele", 24, "treble", { tuning: [67, 60, 64, 69] }], ["Banjo", 105, "treble", { ...octaveBelow, tuning: [67, 50, 55, 59, 62] }],
    ["Mandolina", 25, "treble", { tuning: [55, 62, 69, 76] }], ["Laúd", 24, "treble", octaveBelow], ["Sitar", 104, "treble"],
  ]),
  ...family("Voces", [
    ["Soprano", 52, "treble"], ["Mezzosoprano", 52, "treble"], ["Contralto", 52, "treble"], ["Tenor", 52, "treble", octaveBelow], ["Barítono", 52, "bass"], ["Bajo (voz)", 52, "bass"], ["Coro", 52, "treble"],
  ]),
  ...family("Cuerda frotada", [
    ["Violín", 40, "treble"], ["Viola", 41, "alto"], ["Violonchelo", 42, "bass"], ["Contrabajo", 43, "bass", octaveBelow], ["Cuerdas (conjunto)", 48, "treble"],
  ]),
];

export const stavesOf = (i: Instrument) => i.staves ?? [i.clef];
export const FAMILIES = [...new Set(INSTRUMENTS.map((i) => i.family))];
export const byName = (name: string) => INSTRUMENTS.find((i) => i.name === name)!;

/** Instruments of an ensemble and its families: `[first, last, kind, barlines]` counting instruments from 0. */
export interface Template {
  name: string;
  /** Instrument of the catalog, and the name of the staff when it is not the instrument's. */
  parts: (string | [string, string])[];
  groups?: [number, number, GroupKind, boolean][];
}

export const TEMPLATES: Template[] = [
  { name: "Piano", parts: ["Piano"] },
  { name: "Instrumento solista y piano", parts: ["Violín", "Piano"] },
  { name: "Voz y piano", parts: [["Soprano", "Voz"], "Piano"] },
  { name: "Coro SATB", parts: ["Soprano", "Contralto", "Tenor", ["Bajo (voz)", "Bajo"]], groups: [[0, 3, "bracket", false]] },
  { name: "Coro SATB y piano", parts: ["Soprano", "Contralto", "Tenor", ["Bajo (voz)", "Bajo"], "Piano"], groups: [[0, 3, "bracket", false]] },
  { name: "Cuarteto de cuerda", parts: [["Violín", "Violín I"], ["Violín", "Violín II"], "Viola", "Violonchelo"], groups: [[0, 3, "bracket", true]] },
  { name: "Trío con piano", parts: ["Violín", "Violonchelo", "Piano"], groups: [[0, 1, "bracket", false]] },
  { name: "Quinteto de viento", parts: ["Flauta", "Oboe", "Clarinete en Si♭", "Trompa en Fa", "Fagot"], groups: [[0, 4, "bracket", true]] },
  { name: "Quinteto de metales", parts: [["Trompeta en Si♭", "Trompeta I"], ["Trompeta en Si♭", "Trompeta II"], "Trompa en Fa", "Trombón", "Tuba"], groups: [[0, 4, "bracket", true]] },
  {
    name: "Orquesta de cuerda",
    parts: [["Violín", "Violines I"], ["Violín", "Violines II"], ["Viola", "Violas"], ["Violonchelo", "Violonchelos"], ["Contrabajo", "Contrabajos"]],
    groups: [[0, 4, "bracket", true]],
  },
  {
    name: "Orquesta de cámara",
    parts: ["Flauta", "Oboe", ["Clarinete en Si♭", "Clarinete"], "Fagot", "Trompa en Fa", "Trompeta en Si♭", "Timbales", ["Violín", "Violines I"], ["Violín", "Violines II"], ["Viola", "Violas"], ["Violonchelo", "Violonchelos"], ["Contrabajo", "Contrabajos"]],
    groups: [[0, 3, "bracket", true], [4, 5, "bracket", true], [7, 11, "bracket", true]],
  },
  {
    name: "Big band",
    parts: [["Saxo alto", "Saxo alto I"], ["Saxo alto", "Saxo alto II"], ["Saxo tenor", "Saxo tenor I"], ["Saxo tenor", "Saxo tenor II"], "Saxo barítono", ["Trompeta en Si♭", "Trompeta I"], ["Trompeta en Si♭", "Trompeta II"], ["Trompeta en Si♭", "Trompeta III"], ["Trombón", "Trombón I"], ["Trombón", "Trombón II"], "Trombón bajo", "Guitarra eléctrica (jazz)", "Piano", "Bajo acústico", ["Batería / percusión", "Batería"]],
    groups: [[0, 4, "bracket", true], [5, 7, "bracket", true], [8, 10, "bracket", true]],
  },
  { name: "Dúo de guitarras", parts: [["Guitarra de nailon", "Guitarra I"], ["Guitarra de nailon", "Guitarra II"]], groups: [[0, 1, "bracket", false]] },
  { name: "Banda de rock", parts: [["Soprano", "Voz"], ["Guitarra eléctrica (distorsión)", "Guitarra"], "Bajo eléctrico", ["Batería / percusión", "Batería"]] },
];

/** What the core needs to start a score with this ensemble. */
export function starterOf(t: Template) {
  const parts = t.parts.map((p) => {
    const [from, name] = typeof p === "string" ? [p, p] : p;
    const i = byName(from);
    return { name, staves: stavesOf(i), program: i.program, percussion: i.percussion ?? false, transpose: i.transpose ?? null, tuning: i.tuning ?? null };
  });
  return { parts, groups: (t.groups ?? []).map(([first, last, kind, barlines]) => ({ first, last, kind, barlines })) };
}
