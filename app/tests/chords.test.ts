// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { chordName, type ChordMark } from "../src/types.ts";

const mark = (root: number, bass: number, spelling?: [number, number]): ChordMark => ({ measure: 0, tick: 0, root, bass, quality: "major", spelling });

test("a chord symbol keeps the spelling it was written with", () => {
  assert.equal(chordName(mark(10, 2, [12, 16]), 0), "B♭/D");
  // without one, or when it no longer matches the note, the key decides
  assert.equal(chordName(mark(10, 10), 0), "A♯");
  assert.equal(chordName(mark(10, 10), -1), "B♭");
  assert.equal(chordName(mark(10, 10, [14, 14]), 0), "A♯");
  // a clarinet reads a major second higher
  const bb = { diatonic: -1, chromatic: -2 };
  assert.equal(chordName(mark(10, 10, [12, 12]), 0, bb), "C");
  assert.equal(chordName(mark(11, 11, [7, 7]), 0, bb), "D♭");
});
