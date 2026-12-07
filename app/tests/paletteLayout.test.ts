// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { arrange, currentWorkspace, emptyLayout, move, parseLayout, toggleFavorite, toggleHidden, workspaceLayout } from "../src/paletteLayout.ts";

const all = ["Mis favoritos", "Claves", "Armaduras", "Dinámicas", "Tablatura", "Texto"];

test("palettes can be hidden and reordered", () => {
  let l = emptyLayout();
  assert.deepEqual(arrange(all, l), all);
  l = toggleHidden(l, "Claves");
  assert.deepEqual(arrange(all, l), all.filter((n) => n !== "Claves"));
  l = move(all, l, "Texto", -1);
  assert.deepEqual(arrange(all, l).slice(-2), ["Texto", "Tablatura"]);
  l = move(all, l, "Mis favoritos", -1);
  assert.equal(arrange(all, l)[0], "Mis favoritos");
  l = toggleHidden(l, "Claves");
  assert.ok(arrange(all, l).includes("Claves"));
});

test("workspaces set what is shown and are recognised again", () => {
  const l = workspaceLayout("Guitarra", all, emptyLayout());
  assert.deepEqual(arrange(all, l), ["Mis favoritos", "Armaduras", "Dinámicas", "Tablatura", "Texto"]);
  assert.equal(currentWorkspace(all, l), "Guitarra");
  assert.equal(currentWorkspace(all, workspaceLayout("Avanzado", all, l)), "Avanzado");
  assert.equal(currentWorkspace(all, toggleHidden(l, "Texto")), "Personalizado");
});

test("favourites toggle and a damaged setting is ignored", () => {
  let l = toggleFavorite(emptyLayout(), "mark.slur");
  assert.deepEqual(l.favorites, ["mark.slur"]);
  l = toggleFavorite(l, "mark.slur");
  assert.deepEqual(l.favorites, []);
  assert.deepEqual(parseLayout("no es json"), emptyLayout());
  assert.deepEqual(parseLayout('{"hidden":["a",3],"order":"x"}'), { hidden: ["a"], order: [], favorites: [] });
});
