/** The drum set: General MIDI percussion notes with their staff line and notehead (the same lines as `drumset.xml`, which MuseScore reads). */
export type DrumHead = "normal" | "cross" | "xcircle" | "diamond" | "triangle" | "slash";

export interface Drum {
  midi: number;
  name: string;
  /** MuseScore line: half spaces below the top line (negative: above the staff). */
  line: number;
  head: DrumHead;
  /** Letter that enters it from the keyboard in input mode. */
  key?: string;
}

export const DRUMS: Drum[] = [
  { midi: 36, name: "Bombo", line: 7, head: "normal", key: "c" },
  { midi: 35, name: "Bombo acústico", line: 8, head: "normal" },
  { midi: 38, name: "Caja", line: 3, head: "normal", key: "d" },
  { midi: 37, name: "Aro de caja", line: 3, head: "slash" },
  { midi: 39, name: "Palmas", line: 3, head: "slash" },
  { midi: 50, name: "Tom agudo", line: 1, head: "normal" },
  { midi: 48, name: "Tom medio agudo", line: 1, head: "normal" },
  { midi: 47, name: "Tom medio grave", line: 2, head: "normal" },
  { midi: 45, name: "Tom grave", line: 4, head: "normal" },
  { midi: 43, name: "Tom de piso agudo", line: 5, head: "normal" },
  { midi: 41, name: "Tom de piso", line: 6, head: "normal", key: "b" },
  { midi: 42, name: "Hi-hat cerrado", line: -1, head: "cross", key: "e" },
  { midi: 46, name: "Hi-hat abierto", line: -1, head: "xcircle", key: "f" },
  { midi: 44, name: "Hi-hat de pedal", line: 9, head: "cross" },
  { midi: 51, name: "Ride", line: 0, head: "cross", key: "a" },
  { midi: 53, name: "Campana del ride", line: 0, head: "diamond" },
  { midi: 59, name: "Ride 2", line: 0, head: "cross" },
  { midi: 49, name: "Crash", line: -2, head: "cross", key: "g" },
  { midi: 57, name: "Crash 2", line: -2, head: "cross" },
  { midi: 55, name: "Splash", line: -3, head: "cross" },
  { midi: 52, name: "Platillo chino", line: -3, head: "cross" },
  { midi: 56, name: "Cencerro", line: 1, head: "triangle" },
];

const BY_MIDI = new Map(DRUMS.map((d) => [d.midi, d]));

/** The drum for a MIDI note, if it is in the set. */
export const drumOf = (midi: number): Drum | undefined => BY_MIDI.get(midi);

/** Staff position (half spaces above the bottom line) of a drum note; unknown notes sit on the snare. */
export const drumPos = (midi: number) => 8 - (BY_MIDI.get(midi)?.line ?? 3);

/** Canonical drum note for a clicked staff position (used for mouse entry). */
export const drumFromPos = (pos: number): number => {
  const table: Record<number, number> = { [-1]: 44, 1: 36, 2: 41, 3: 43, 4: 45, 5: 38, 6: 47, 7: 50, 8: 51, 9: 42, 10: 49 };
  return table[pos] ?? (pos < 1 ? 36 : 49);
};

/** Keyboard entry for percussion staves: letter -> GM drum note. */
export const DRUM_KEYS: Record<string, number> = Object.fromEntries(DRUMS.filter((d) => d.key).map((d) => [d.key!, d.midi]));

/** Notes that are drawn with cross-shaped heads. */
export const DRUM_X = new Set(DRUMS.filter((d) => d.head === "cross").map((d) => d.midi));

/** SMuFL notehead of a drum for a note of this length (in ticks), or null for the ordinary one. */
export const drumHeadGlyph = (midi: number, ticks: number): number | null => {
  const head = BY_MIDI.get(midi)?.head;
  const short = ticks < 960;
  switch (head) {
    case "cross": return short ? 0xe0a9 : ticks < 1920 ? 0xe0a8 : 0xe0a7;
    case "xcircle": return 0xe0b3;
    case "diamond": return short ? 0xe0db : ticks < 1920 ? 0xe0da : 0xe0d9;
    case "triangle": return short ? 0xe0be : ticks < 1920 ? 0xe0bd : 0xe0bc;
    case "slash": return short ? 0xe0cf : 0xe0d1;
    default: return null;
  }
};
