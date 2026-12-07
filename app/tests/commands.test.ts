// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { chordsFor, createRegistry, displayShortcut, parseShortcut, shortcutOf, type Command } from "../src/commands.ts";

const cmd = (id: string, ...keys: string[]): Command => ({ id, label: id, keys, run: () => id });

test("two commands cannot claim one shortcut or one id", () => {
  assert.throws(() => createRegistry([cmd("tie", "T"), cmd("text", "t")]), /dos órdenes: tie y text/);
  assert.throws(() => createRegistry([cmd("a"), cmd("a")]), /repetida/);
  createRegistry([cmd("tie", "T"), cmd("tenuto", "Shift+T"), cmd("text", "Ctrl+T")]);
});

test("the most specific shortcut wins and the plain one answers with extra Shift", () => {
  const r = createRegistry([cmd("tie", "T"), cmd("tenuto", "Shift+T"), cmd("text", "Ctrl+T"), cmd("slur", "S"), cmd("undo", "Ctrl+Z"), cmd("redo", "Ctrl+Y", "Ctrl+Shift+Z"), cmd("voice", "Ctrl+Alt+1"), cmd("tuplet", "Ctrl+5"), cmd("less", "<"), cmd("sharp", "+", "="), cmd("play", "Space"), cmd("up", "Ctrl+ArrowUp")]);
  const id = (key: string, mods: object = {}) => r.match({ key, ...mods })?.id;
  assert.equal(id("t"), "tie");
  assert.equal(id("T", { shiftKey: true }), "tenuto");
  assert.equal(id("t", { ctrlKey: true }), "text");
  assert.equal(id("t", { metaKey: true }), "text");
  assert.equal(id("S", { shiftKey: true }), "slur");
  assert.equal(id("z", { ctrlKey: true }), "undo");
  assert.equal(id("Z", { ctrlKey: true, shiftKey: true }), "redo");
  assert.equal(id("1", { ctrlKey: true, altKey: true }), "voice");
  assert.equal(id("1", { ctrlKey: true }), undefined);
  assert.equal(id("5", { ctrlKey: true, altKey: true }), "tuplet");
  assert.equal(id("<", { shiftKey: true }), "less");
  assert.equal(id("+"), "sharp");
  assert.equal(id("="), "sharp");
  assert.equal(id(" "), "play");
  assert.equal(id("ArrowUp", { ctrlKey: true }), "up");
  assert.equal(id("t", { altKey: true }), undefined);
  assert.equal(id("x"), undefined);
});

test("shortcut text", () => {
  assert.equal(parseShortcut("Ctrl++"), "ctrl++");
  assert.equal(parseShortcut("+"), "+");
  assert.deepEqual(chordsFor({ key: "a", altKey: true }), []);
  assert.deepEqual(chordsFor({ key: "ArrowUp", altKey: true }), ["alt+arrowup"]);
  assert.equal(displayShortcut("Shift+ArrowLeft"), "Mayús+←");
  assert.equal(displayShortcut("Ctrl+Shift+Z"), "Ctrl+Mayús+Z");
  assert.equal(displayShortcut("Space"), "Espacio");
  assert.equal(displayShortcut("Shift+End"), "Mayús+Fin");
});

test("shortcuts can be changed, saved and restored", () => {
  const r = createRegistry([cmd("tie", "T"), cmd("slur", "S"), cmd("undo", "Ctrl+Z"), cmd("none")]);
  assert.equal(r.owner("S", "tie")?.id, "slur");
  const lost = r.setKeys("tie", ["S"]);
  assert.deepEqual(lost.map((c) => c.id), ["slur"]);
  assert.equal(r.match({ key: "s" })?.id, "tie");
  assert.equal(r.match({ key: "t" }), undefined);
  assert.deepEqual(r.overrides(), { tie: ["S"], slur: [] });
  const saved = JSON.parse(JSON.stringify(r.overrides()));
  const r2 = createRegistry([cmd("tie", "T"), cmd("slur", "S"), cmd("undo", "Ctrl+Z"), cmd("none")]);
  r2.load({ ...saved, ghost: ["X"], undo: ["Ctrl+"] });
  assert.equal(r2.match({ key: "s" })?.id, "tie");
  assert.equal(r2.match({ key: "z", ctrlKey: true })?.id, "undo");
  r2.reset();
  assert.deepEqual(r2.overrides(), {});
  assert.equal(r2.match({ key: "t" })?.id, "tie");
});

test("a key press becomes the shortcut text commands use", () => {
  assert.equal(shortcutOf({ key: "f", ctrlKey: true, shiftKey: true }), "Ctrl+Shift+F");
  assert.equal(shortcutOf({ key: " " }), "Space");
  assert.equal(shortcutOf({ key: "ArrowUp", altKey: true }), "Alt+ArrowUp");
  assert.equal(shortcutOf({ key: "Control", ctrlKey: true }), undefined);
});
