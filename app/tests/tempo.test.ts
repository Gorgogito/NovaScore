import assert from "node:assert/strict";
import { test } from "node:test";
import { clock } from "../src/tempo.ts";

test("seconds follow the tempo changes", () => {
  // one beat per second, then two, then half
  const at = clock([[0, 60], [960, 120], [1920, 30]]);
  assert.deepEqual([0, 480, 960, 1440, 1920, 2400].map(at), [0, 1, 2, 2.5, 3, 5]);
});

test("without a map the default tempo applies", () => {
  assert.equal(clock([])(480), 0.6);
});
