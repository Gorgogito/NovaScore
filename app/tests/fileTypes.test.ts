// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileKind, openFilters, recentLabel } from "../src/fileTypes.ts";

test("how each file is opened", () => {
  assert.equal(fileKind("C:\\a\\B.MSCZ"), "score");
  assert.equal(fileKind("/a/b.mxl"), "score");
  assert.equal(fileKind("b.Mid"), "midi");
  assert.equal(fileKind("b.m4a"), "audio");
  assert.equal(fileKind("b.PDF"), "print");
  assert.equal(fileKind("C:\\carpeta.wav\\sinextension"), "score");
  assert.ok(openFilters()[0].extensions.includes("mscz") && openFilters()[0].extensions.includes("pdf"));
});

test("recent files show the folder only when the name repeats", () => {
  const list = ["C:\\uno\\a.nova", "C:\\dos\\a.nova", "C:\\dos\\b.mscz"];
  assert.deepEqual(list.map((_, i) => recentLabel(list, i)), ["a.nova (uno)", "a.nova (dos)", "b.mscz"]);
  assert.equal(recentLabel(list, 7), "");
});
