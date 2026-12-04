/** How to write a key played on a MIDI keyboard, which says nothing about sharps or flats. */
import type { Pitch } from "./types";

const SEMI = [0, 2, 4, 5, 7, 9, 11];
/** Steps (C = 0) in the order sharps are added to a key signature; flats go the other way round. */
const SHARP_ORDER = [3, 0, 4, 1, 5, 2, 6];

const alterIn = (fifths: number, step: number) => {
  const i = SHARP_ORDER.indexOf(step);
  return fifths > 0 ? (i < fifths ? 1 : 0) : 6 - i < -fifths ? -1 : 0;
};

/** The note of the key if the sound belongs to it; else the natural; else a sharp, or a flat in flat keys. */
export function spellMidi(midi: number, fifths: number): Pitch {
  const as = (step: number, alter: number): Pitch | null => {
    const c = midi - alter - SEMI[step];
    return ((c % 12) + 12) % 12 === 0 ? { step, alter, octave: Math.floor(c / 12) - 1 } : null;
  };
  const find = (alter: (step: number) => number) => {
    for (let step = 0; step < 7; step++) {
      const p = as(step, alter(step));
      if (p) return p;
    }
    return null;
  };
  return (find((step) => alterIn(fifths, step)) ?? find(() => 0) ?? find(() => (fifths < 0 ? -1 : 1)))!;
}
