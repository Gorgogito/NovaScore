// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { existingRefs, firstOfParts, lanesOf, mainLanes, makeSelection, rangeRefs, refKey } from "../src/selection.ts";
import type { Cursor, Score } from "../src/types.ts";

const note = (start: number, ticks: number) => ({ start, ticks, kind: "note", pitches: [], tie: false });
const rest = (start: number, ticks: number) => ({ start, ticks, kind: "rest" });
/** Two parts, two measures; the first part has a second voice with a half note in measure 1. */
const score = {
  parts: [
    { measures: [{ events: [note(0, 480), note(480, 480), rest(960, 960)], voices: [[note(0, 960), rest(960, 960)]] }, { events: [rest(0, 1920)] }] },
    { measures: [{ events: [rest(0, 480), note(480, 1440)] }, { events: [note(0, 1920)] }] },
  ],
} as unknown as Score;

const cur = (part: number, voice: number, m: number, start: number): Cursor => ({ part, voice, m, start });
const keys = (refs: ReturnType<typeof rangeRefs>) => refs.map(refKey);

test("inside one voice the range follows that voice, in either direction", () => {
  const expected = ["0:0:0:0", "0:0:0:480"];
  assert.deepEqual(keys(rangeRefs(score, cur(0, 0, 0, 0), cur(0, 0, 0, 480), false)), expected);
  assert.deepEqual(keys(rangeRefs(score, cur(0, 0, 0, 480), cur(0, 0, 0, 0), false)), expected);
});

test("across parts it takes every voice over the time both ends span", () => {
  assert.deepEqual(keys(rangeRefs(score, cur(0, 0, 0, 0), cur(1, 0, 0, 480), false)), ["0:0:0:0", "0:0:0:480", "0:0:0:960", "0:1:0:0", "0:1:0:960", "1:0:0:0", "1:0:0:480"]);
  // the end is where the longer endpoint finishes: a half note in voice 2 covers the second quarter
  assert.deepEqual(keys(rangeRefs(score, cur(0, 1, 0, 0), cur(0, 0, 0, 0), false)), ["0:0:0:0", "0:0:0:480", "0:1:0:0"]);
});

test("a whole measure with all voices", () => {
  assert.equal(rangeRefs(score, cur(0, 0, 0, 0), cur(0, 0, 0, 960), true).length, 5);
});

test("lanes, main voice of each part and first note of each part", () => {
  const refs = rangeRefs(score, cur(0, 0, 0, 0), cur(1, 0, 1, 0), true);
  assert.deepEqual(lanesOf(refs).map((l) => `${l.part}:${l.voice}`), ["0:0", "0:1", "1:0"]);
  assert.deepEqual(mainLanes(score, refs).map((l) => [l.part, l.voice, refKey(l.first), refKey(l.last)]), [[0, 0, "0:0:0:0", "0:0:0:480"], [1, 0, "1:0:0:480", "1:0:1:0"]]);
  assert.deepEqual(firstOfParts(score, refs).map(refKey), ["0:0:0:0", "1:0:0:480"]);
});

test("stale references are dropped and an empty list is no selection", () => {
  assert.deepEqual(existingRefs(score, [{ part: 0, voice: 0, measure: 0, start: 240 }, { part: 5, voice: 0, measure: 0, start: 0 }]), []);
  assert.equal(makeSelection([]), null);
  assert.deepEqual(rangeRefs(score, cur(0, 0, 0, 0), cur(7, 0, 0, 0), false), []);
});
