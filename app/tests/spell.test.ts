// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { spellMidi } from "../src/spell.ts";

const name = (midi: number, fifths: number) => {
  const p = spellMidi(midi, fifths);
  return ["bb", "b", "", "#", "x"][p.alter + 2] + "CDEFGAB"[p.step] + p.octave;
};

test("keys of a MIDI keyboard are spelled with the key signature", () => {
  assert.deepEqual([60, 61, 66, 70].map((n) => name(n, 0)), ["C4", "#C4", "#F4", "#A4"]);
  assert.deepEqual([61, 70, 71].map((n) => name(n, -1)), ["bD4", "bB4", "B4"]);
  assert.deepEqual([66, 65].map((n) => name(n, 2)), ["#F4", "F4"]);
  // notes of the key that cross the octave
  assert.equal(name(60, 7), "#B3");
  assert.equal(name(71, -7), "bC5");
  for (let f = -7; f <= 7; f++) {
    for (let midi = 21; midi <= 108; midi++) {
      const p = spellMidi(midi, f);
      assert.equal((p.octave + 1) * 12 + [0, 2, 4, 5, 7, 9, 11][p.step] + p.alter, midi);
    }
  }
});
