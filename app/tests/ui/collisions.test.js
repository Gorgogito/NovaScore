// Marks must not land on notes or on each other: a crowded score, measured on what is really drawn.
import fs from "node:fs";
import path from "node:path";
import { ROOT, uiTest } from "./driver.js";

/** Boxes of everything drawn that has to stay clear, in score units. Music glyphs have boxes far taller than their
 *  ink, so noteheads and dynamics are measured from where they are placed. */
const BOXES = `(() => {
  const out = [];
  const add = (kind, el, x1, y1, x2, y2) => out.push({ kind, text: el.textContent, x1, y1, x2, y2 });
  for (const c of ["staff-text", "expression", "system-text", "tempo-mark", "chord-symbol", "lyric", "measure-number", "tempo-line", "score-title", "score-composer"])
    for (const el of document.querySelectorAll("svg.score text." + c)) {
      // the visible copy only: the ones used to click are drawn a second time
      if (el.closest(".mark-hits")) continue;
      const x = +el.getAttribute("x"), y = +el.getAttribute("y"), size = +el.getAttribute("font-size");
      const w = el.getComputedTextLength();
      const from = el.getAttribute("text-anchor") === "middle" ? x - w / 2 : x;
      add(c, el, from, y - size * 0.72, from + w, y + size * 0.2);
    }
  for (const el of document.querySelectorAll("svg.score .rehearsal rect")) add("rehearsal", el, +el.getAttribute("x"), +el.getAttribute("y"), +el.getAttribute("x") + +el.getAttribute("width"), +el.getAttribute("y") + +el.getAttribute("height"));
  for (const el of document.querySelectorAll("svg.score text.dynamic")) if (!el.closest(".mark-hits")) add("dynamic", el, +el.getAttribute("x"), +el.getAttribute("y") - 10, +el.getAttribute("x") + 20, +el.getAttribute("y") + 3);
  for (const el of document.querySelectorAll('svg.score text[font-family="Bravura"]')) {
    const code = el.textContent.codePointAt(0);
    if (el.closest(".mark-hits") || el.closest(".tempo-mark")) continue;
    const x = +el.getAttribute("x"), y = +el.getAttribute("y");
    if (code === 0xe650) add("pedal", el, x, y - 18, x + 32, y + 3);
    if (code < 0xe0a0 || code > 0xe0a9) continue;
    add("head", el, x + 1, y - 4, x + 11, y + 4);
  }
  // hairpins: where their two lines are
  for (const el of document.querySelectorAll("svg.score path.hairpin")) {
    const b = el.getBBox();
    add("hairpin", el, b.x, b.y, b.x + b.width, b.y + b.height);
  }
  return out;
})()`;

uiTest("sin colisiones", async (app, check) => {
  const { ev } = app;
  const file = path.join(app.dir, "colisiones.musicxml");
  fs.copyFileSync(path.join(ROOT, "samples/colisiones.musicxml"), file);
  await app.start(file);
  const boxes = await ev(BOXES);
  const kinds = new Set(boxes.map((b) => b.kind));
  check("se dibuja todo lo que se mide", ["staff-text", "expression", "system-text", "chord-symbol", "lyric", "rehearsal", "dynamic", "head", "score-title", "hairpin", "pedal"].every((k) => kinds.has(k)), [...kinds]);
  const clash = [];
  for (let i = 0; i < boxes.length; i++)
    for (let j = i + 1; j < boxes.length; j++) {
      const a = boxes[i], b = boxes[j];
      if (a.kind === b.kind && (a.kind === "head" || a.kind === "hairpin")) continue; // chords, and the two lines of a hairpin
      const dx = Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1);
      const dy = Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1);
      if (dx > 1 && dy > 1) clash.push(`${a.kind} «${a.kind === "head" ? "" : a.text}» sobre ${b.kind} «${b.kind === "head" ? "" : b.text}» (${dx.toFixed(0)}×${dy.toFixed(0)})`);
    }
  check("nada se pisa", clash.length === 0, clash);
});
