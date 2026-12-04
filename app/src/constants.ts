import type { Pitch } from "./types";

/** Ticks of each duration key (3 = semicorchea … 7 = redonda). */
/** Note values by their key, as in MuseScore: 1 = 64th … 8 = breve. */
export const BASE: Record<number, number> = { 1: 30, 2: 60, 3: 120, 4: 240, 5: 480, 6: 960, 7: 1920, 8: 3840 };
export const DUR_LABEL: Record<number, string> = { 1: "𝅘𝅥𝅱", 2: "𝅘𝅥𝅰", 3: "𝅘𝅥𝅯", 4: "♪", 5: "♩", 6: "𝅗𝅥", 7: "𝅝", 8: "𝅜" };
/** Length of a value with `dots` dots; each one needs a value of at least a 64th to add. */
export const dottedTicks = (base: number, dots: number) => base * (2 - 0.5 ** dots);
export const dotsFit = (base: number, dots: number) => base / 2 ** dots >= 30;
export const KEY_NAMES = ["Do♭ M", "Sol♭ M", "Re♭ M", "La♭ M", "Mi♭ M", "Si♭ M", "Fa M", "Do M", "Sol M", "Re M", "La M", "Mi M", "Si M", "Fa♯ M", "Do♯ M"];
export const TIME_SIGS = ["2/4", "3/4", "4/4", "5/4", "6/8", "9/8", "12/8", "2/2", "3/8"];
export const LETTER_STEP: Record<string, number> = { c: 0, d: 1, e: 2, f: 3, g: 4, a: 5, b: 6 };

/** Spell a MIDI note number as a pitch (used for drum notes). */
const SHARP_SPELL: [number, number][] = [[0, 0], [0, 1], [1, 0], [1, 1], [2, 0], [3, 0], [3, 1], [4, 0], [4, 1], [5, 0], [5, 1], [6, 0]];
export const pitchFromMidi = (midi: number): Pitch => {
  const [step, alter] = SHARP_SPELL[((midi % 12) + 12) % 12];
  return { step, alter, octave: Math.floor(midi / 12) - 1 };
};
