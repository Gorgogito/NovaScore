// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { describeCursor, describeEvent } from "../src/describe.ts";

test("a note, a chord and a rest are said in words", () => {
  const note = (steps: [number, number, number][], ticks: number, tie = false) => ({ kind: "note", start: 0, ticks, tie, pitches: steps.map(([step, alter, octave]) => ({ step, alter, octave })) }) as never;
  assert.equal(describeEvent(note([[0, 1, 4]], 480)), "do sostenido 4, negra");
  assert.equal(describeEvent(note([[4, 0, 4], [0, 0, 4], [2, 0, 4]], 720)), "acorde de 3 notas: do 4, mi 4, sol 4, negra con puntillo");
  assert.equal(describeEvent(note([[6, -1, 3]], 1920, true)), "si bemol 3, redonda, ligada a la siguiente");
  assert.equal(describeEvent({ kind: "rest", start: 0, ticks: 240 } as never), "silencio de corchea");
});

test("the cursor says its place", () => {
  const score = { time: { num: 4, den: 4 }, parts: [{ name: "Piano", measures: [{ events: [{ kind: "note", start: 0, ticks: 480, tie: false, pitches: [{ step: 5, alter: 0, octave: 4 }] }] }, { events: [], voices: [[{ kind: "rest", start: 480, ticks: 480 }]] }] }] } as never;
  assert.equal(describeCursor(score, { part: 0, voice: 0, m: 0, start: 0 }), "Compás 1, tiempo 1, voz 1, Piano: la 4, negra");
  assert.equal(describeCursor(score, { part: 0, voice: 1, m: 1, start: 480 }), "Compás 2, tiempo 2, voz 2, Piano: silencio de negra");
  assert.equal(describeCursor(score, { part: 0, voice: 0, m: 1, start: 0 }), "Compás 2, tiempo 1, voz 1, Piano: vacío");
});
