// The score the application starts with, drawing only what is on screen, and exporting a PDF.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { EXE, ROOT, sleep, uiTest } from "./driver.js";

uiTest("partitura nueva: piano a dos pentagramas", async (app, check) => {
  await app.start(null);
  const shape = async () => (await app.score()).parts.map((p) => `${p.name}:${p.clef}${p.joined ? "+" : ""}`).join("|");
  check("al arrancar", (await shape()) === "Piano:treble|Piano:bass+", await shape());
  check("con llave", await app.ev(`document.querySelectorAll("svg.score text.brace").length > 0`));
  for (const k of ["n", "5", "c", "Escape"]) await app.key(k);
  check("se escribe en el superior", (await app.score()).parts[0].measures[0].events[0].kind === "note");
});

uiTest("en pantalla solo se dibujan los sistemas visibles", async (app, check) => {
  await app.start(null);
  await app.invoke("new_score", { title: "Larga", num: 4, den: 4, fifths: 0, measures: 200 });
  await app.reload();
  /** Measure numbers drawn, those inside the visible area, and whether something is drawn beyond each edge. */
  const state = () => app.ev(`(() => {
    const view = document.querySelector(".canvas").getBoundingClientRect();
    const all = [...document.querySelectorAll('svg.score text[font-size="10"]:not([font-style])')].map((t) => ({ n: +t.textContent, y: t.getBoundingClientRect().y })).filter((t) => t.n);
    return { drawn: all.length, visible: all.filter((t) => t.y >= view.top && t.y <= view.bottom).map((t) => t.n), above: all.some((t) => t.y < view.top), below: all.some((t) => t.y > view.bottom) };
  })()`);
  const scrollTo = async (f) => {
    await app.ev(`(() => { const c = document.querySelector(".canvas"); c.scrollTop = (c.scrollHeight - c.clientHeight) * ${f}; })()`);
    await sleep(400);
  };
  const top = await state();
  check("arriba se ve el compás 1 y no se dibuja todo", top.visible.includes(1) && top.drawn < 80, top);
  await scrollTo(0.5);
  const middle = await state();
  check("en medio hay compases", middle.visible.length > 0 && middle.visible[0] > 50 && middle.drawn < 100, middle);
  check("con margen dibujado a ambos lados", middle.above && middle.below, middle);
  await scrollTo(1);
  check("al final llega al último compás", (await state()).visible.includes(200));
  await scrollTo(0);
  const back = await state();
  check("de vuelta arriba", back.visible.includes(1), back);
  for (let i = 0; i < 5; i++) await app.command("view.zoomOut");
  await sleep(400);
  const small = await state();
  check("al alejar se dibujan más", small.visible.length > back.visible.length, [back.visible.length, small.visible.length]);
});

uiTest("la página sigue a la reproducción", async (app, check) => {
  await app.start(null);
  // it needs notes: a score of rests alone has nothing to play and stops at once
  await app.invoke("import_musicxml", { path: path.join(ROOT, "samples/long.musicxml") });
  await app.invoke("set_tempo_at", { measure: 0, tick: 0, bpm: 300 });
  await app.reload();
  const scrolled = () => app.ev(`document.querySelector(".canvas").scrollTop`);
  /** Whether the highlighted note or rest is inside the visible area. */
  const playingVisible = () => app.ev(`(() => {
    const view = document.querySelector(".canvas").getBoundingClientRect();
    const r = document.querySelector('svg.score rect[fill="var(--play)"]')?.getBoundingClientRect();
    return r ? r.top >= view.top && r.bottom <= view.bottom : null;
  })()`);
  check("empieza arriba", (await scrolled()) === 0);
  await app.click('.topbar [data-command="play.toggle"]');
  const seen = [];
  // 48 measures at 300: 38 s
  for (let i = 0; i < 12; i++) {
    await sleep(2000);
    seen.push([await scrolled(), await playingVisible()]);
  }
  check("la página baja", seen.at(-1)[0] > 500, seen);
  check("lo que suena queda a la vista", seen.filter((s) => s[1] === false).length === 0 && seen.filter((s) => s[1]).length >= 8, seen);
});

uiTest("exportar a PDF sin interacción", async (app, check) => {
  const out = path.join(app.dir, "salida.pdf");
  execFileSync(EXE, [path.join(ROOT, "samples/piano.musicxml")], { env: { ...process.env, NOVASCORE_EXPORT_PDF: out, NOVASCORE_DATA_DIR: app.dir, WEBVIEW2_USER_DATA_FOLDER: path.join(app.dir, "webview") }, timeout: 90000 });
  check("escribe un PDF", fs.existsSync(out) && fs.readFileSync(out).subarray(0, 5).toString() === "%PDF-" && fs.statSync(out).size > 10000);
});
