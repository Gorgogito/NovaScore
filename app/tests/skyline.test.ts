// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { GAP, placeRow, Skyline } from "../src/skyline.ts";

const staff = () => {
  const sky = new Skyline();
  sky.add(0, 100, 0, 40);
  return sky;
};

test("a mark that is clear stays where it is", () => {
  assert.equal(staff().pushUp(10, 30, -20, -8), 0);
  assert.equal(staff().pushDown(10, 30, 60, 70), 0);
});

test("a mark moves just past what is in its way, and past what it meets on the way", () => {
  const sky = staff();
  sky.add(10, 20, -15, -5);
  const shift = sky.pushUp(12, 30, -20, -8);
  assert.equal(-8 + shift, -15 - GAP);
  sky.add(25, 40, -40, -20);
  assert.equal(-8 + sky.pushUp(12, 30, -20, -8), -40 - GAP);
  assert.equal(30 + staff().pushDown(0, 10, 30, 50), 40 + GAP);
});

test("only what shares its x is in the way", () => {
  const sky = staff();
  sky.add(50, 60, -30, -10);
  assert.equal(sky.pushUp(10, 40, -20, -8), 0);
});

test("a row of marks moves together and takes its room", () => {
  const sky = staff();
  sky.add(50, 60, 40, 70);
  const row = [
    { key: "a", x1: 0, x2: 10, y1: 50, y2: 60 },
    { key: "b", x1: 52, x2: 70, y1: 50, y2: 60 },
  ];
  assert.equal(placeRow(sky, row, "down"), 70 + GAP - 50);
  assert.deepEqual(sky.extent(0, 40), [0, 70 + GAP + 10]);
});

test("how far apart two skylines must be", () => {
  const upper = staff();
  upper.add(10, 20, 40, 75);
  const lower = staff();
  lower.add(15, 30, -25, 0);
  lower.add(80, 90, -90, 0); // nothing of the upper one there but the staff
  assert.equal(upper.clearance(lower, 4), 40 + 90 + 4);
  const alone = new Skyline();
  alone.add(200, 210, -5, 0);
  assert.equal(upper.clearance(alone, 4), 0);
});
