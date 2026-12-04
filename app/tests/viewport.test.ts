// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { followScroll, systemsInBand } from "../src/viewport.ts";

const tops = [110, 400, 690, 980];

test("only the systems that touch the band are drawn", () => {
  assert.deepEqual(systemsInBand(tops, 1270, 0, 200), [0, 0]);
  assert.deepEqual(systemsInBand(tops, 1270, 420, 600), [1, 2]); // the next one starts right above the band's end
  assert.deepEqual(systemsInBand(tops, 1270, 420, 580), [1, 1]);
  assert.deepEqual(systemsInBand(tops, 1270, 0, 5000), [0, 3]);
});

test("the page only moves when the system being played is not all on screen", () => {
  assert.equal(followScroll(100, 400, 800), 0);
  assert.equal(followScroll(700, 1000, 800), 676); // below: brought near the upper edge
  assert.equal(followScroll(-500, -200, 800), -524); // above, after a repeat
  assert.equal(followScroll(300, 1500, 800), 300); // taller than the window: its top goes to the upper edge
});

test("a band past the end or an empty score", () => {
  assert.deepEqual(systemsInBand(tops, 1270, 9000, 9500), [3, 3]);
  assert.deepEqual(systemsInBand([], 0, 0, 100), [0, -1]);
});
