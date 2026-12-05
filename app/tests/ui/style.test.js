// Score data, text styles, header and footer, text frames, text format of one element and style files.
import fs from "node:fs";
import path from "node:path";
import { ROOT, uiTest } from "./driver.js";

uiTest("estilo, marcos, encabezado y formato de texto", async (app, check) => {
  const { ev, score, invoke, click, settle } = app;
  const file = path.join(app.dir, "ajustes.musicxml");
  fs.copyFileSync(path.join(ROOT, "samples/ajustes.musicxml"), file);
  await app.start(file);

  const attr = (selector, name) => ev(`document.querySelector('svg.score ${selector}')?.getAttribute("${name}") ?? null`);
  const text = (selector) => ev(`[...document.querySelectorAll('svg.score ${selector}')].map((e) => e.textContent).join("|")`);
  /** Type into a field of a dialog or panel, as the user would leave it. */
  const fill = async (selector, value) => {
    await ev(`(() => { const i = document.querySelector('${selector}'); if (i.type === "checkbox") i.checked = ${JSON.stringify(value)}; else i.value = ${JSON.stringify(value)}; for (const t of ["input", "change"]) i.dispatchEvent(new Event(t, { bubbles: true })); })()`);
    await settle(100);
  };
  const submit = async (dialog) => {
    await click(`.${dialog} button[type="submit"]`);
    await settle(200);
  };
  const menu = async (title, id) => {
    await ev(`[...document.querySelectorAll(".menu-title")].find((m) => m.textContent === ${JSON.stringify(title)}).click()`);
    await settle(100);
    await ev(`document.querySelector('.menu-popup [data-command="${id}"]').click()`);
    await settle(150);
  };

  await menu("Archivo", "file.properties");
  await fill('.score-dialog [name="subtitle"]', "Segunda versión");
  await fill('.score-dialog [name="lyricist"]', "Letrista");
  await fill('.score-dialog [name="copyright"]', "© Prueba");
  await submit("score-dialog");
  let s = await score();
  check("datos de la partitura", s.subtitle === "Segunda versión" && s.lyricist === "Letrista" && s.copyright === "© Prueba", s);
  check("se dibujan subtítulo y letrista", (await text(".score-subtitle")) === "Segunda versión" && (await text(".score-lyricist")) === "Letrista");

  await menu("Archivo", "file.style");
  await fill('[data-style="title-size"]', "33");
  await fill('[data-style="title-italic"]', true);
  await fill('[data-style="staff-face"]', "Arial");
  await fill('.style-dialog [name="own"]', true);
  await fill('.style-dialog [name="header-0"]', "$:workTitle:");
  await fill('.style-dialog [name="header_first"]', true);
  await submit("style-dialog");
  s = await score();
  check("estilo guardado", s.text_styles?.title?.size === 33 && s.text_styles.title.italic === true && s.text_styles.staff.face === "Arial", s.text_styles);
  check("el título crece y va en cursiva", (await attr(".score-title", "font-size")) === "39" && (await attr(".score-title", "font-style")) === "italic", [await attr(".score-title", "font-size"), await attr(".score-title", "font-style")]);
  check("los textos de pentagrama usan la fuente", (await attr(".staff-text", "font-family")).includes("Arial"));
  check("encabezado y pie en la página", (await text(".page-header")).startsWith("Ajustes manuales") && (await text(".page-footer")) === "© Prueba", [await text(".page-header"), await text(".page-footer")]);

  const mss = path.join(app.dir, "estilo.mss");
  await invoke("save_style", { path: mss });
  check("archivo de estilo", fs.readFileSync(mss, "utf8").includes("<titleFontSize>33</titleFontSize>"));
  await invoke("set_style", { textStyles: {}, headerFooter: null });
  await invoke("load_style", { path: mss });
  s = await score();
  check("cargar el estilo lo devuelve", s.text_styles?.title?.size === 33 && s.header_footer?.header[0] === "$:workTitle:", s);
  await app.reload();

  // a frame before the third measure
  await click('[data-tab="properties"]');
  await app.key("Home");
  // to the third measure
  for (let i = 0; i < 12 && !(await ev(`document.body.textContent.includes("Compás 3 ·")`)); i++) await app.key("ArrowRight");
  await ev(`[...document.querySelectorAll(".menu-title")].find((m) => m.textContent === "Añadir").click()`);
  await settle(100);
  await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find((m) => m.querySelector(".menu-label").textContent === "Texto").click()`);
  await settle(100);
  await ev(`document.querySelector('.menu-popup [data-command="text.frame"]').click()`);
  await settle(200);
  s = await score();
  const at = s.parts[0].measures.findIndex((m) => m.frame);
  check("marco antes del compás elegido", at === 2, [at, await ev(`document.querySelector(".statusbar, .status")?.textContent`)]);
  await fill('[data-prop="height"]', "14");
  await fill('[data-prop="frame-text"]', "Segunda parte\nTrío");
  s = await score();
  check("texto y altura del marco", s.parts[0].measures[2].frame.height === 140 && s.parts[0].measures[2].frame.text === "Segunda parte\nTrío", s.parts[0].measures[2].frame);
  check("se dibuja en dos líneas", (await text(".text-frame text")) === "Segunda parte|Trío", await text(".text-frame text"));
  const gap = await ev(`(() => { const f = document.querySelector("svg.score .text-frame rect"); return [+f.getAttribute("y"), +f.getAttribute("height")]; })()`);
  check("con su altura", gap[1] === 140, gap);
  await click('[data-prop="remove"]');
  check("quitar el marco", !(await score()).parts[0].measures[2].frame);

  // the format of one text
  const [x, y] = await ev(`(() => { const r = [...document.querySelectorAll("svg.score .staff-text")].find((e) => !e.closest(".mark-hits")); r.scrollIntoView({ block: "center" }); const b = r.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
  await app.mouse([x, y]);
  await fill('[data-prop="size"]', "20");
  await fill('[data-prop="bold"]', true);
  const how = (await score()).parts[0].measures[0].events.flatMap((e) => e.adjust ?? []).find((a) => a.of === "text");
  check("formato del texto elegido", how?.size === 20 && how.bold === true, how);
  check("y se dibuja así", (await attr(".staff-text", "font-size")) === "26" && (await attr(".staff-text", "font-weight")) === "700");
});
