// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { pageWidthFor, paginate, systemPitch } from "../src/paginate.ts";
import type { LayoutResult } from "../src/layout.ts";

const layout = (width: number, pitch: number, n: number): LayoutResult => ({
  width,
  height: 110 + n * pitch,
  systems: Array.from({ length: n }, (_, i) => ({ top: 110 + i * pitch, measures: [] })),
  staffTops: () => [],
  tabDy: 0,
});
const shown = (p: LayoutResult) => p.systems.filter((s) => !s.hidden);

test("a score that fits keeps the usual page", () => {
  assert.equal(pageWidthFor(290), 1000);
  const pages = paginate(layout(1000, 290, 10));
  assert.deepEqual([pages[0].width, pages[0].height], [1000, 1414]);
  assert.deepEqual(pages.map((p) => shown(p).length), [4, 4, 2]);
});

test("a system taller than the page gets a bigger page that holds it", () => {
  const pitch = 2300;
  const width = pageWidthFor(pitch);
  assert.ok(width > 1000);
  const pages = paginate(layout(width, pitch, 3));
  assert.equal(pages.length, 3);
  for (const p of pages) {
    assert.ok(Math.abs(p.height / p.width - 1.414) < 0.001);
    // from the top of the system to the next one's, it all falls inside the page
    assert.ok(shown(p)[0].top + pitch <= p.height, `${shown(p)[0].top} + ${pitch} > ${p.height}`);
  }
});

test("one system and no systems", () => {
  assert.equal(systemPitch(layout(1000, 500, 1)), 500);
  assert.equal(paginate(layout(1000, 500, 0)).length, 1);
});
