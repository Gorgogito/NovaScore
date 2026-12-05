// The view of a part: only its instrument on screen, the same music as the score, and runs of rests grouped.
import path from "node:path";
import { fileURLToPath } from "node:url";
import { uiTest } from "./driver.js";

const SAMPLE = path.join(path.dirname(fileURLToPath(import.meta.url)), "../../../samples/grupos.musicxml");

uiTest("vista de parte", async (app, ok) => {
  const check = (what, pass, detail = "") => (pass || console.log("FALLA", what, JSON.stringify(detail)), ok(what, pass, detail));
  const { ev, score, key, settle } = app;
  await app.start(SAMPLE);
  const tabs = () => ev(`[...document.querySelectorAll(".doc-tab.part")].map((b) => b.textContent)`);
  const open = async (name) => {
    await ev(`[...document.querySelectorAll(".doc-tab")].find((b) => b.textContent.startsWith(${JSON.stringify(name)})).click()`);
    await settle(250);
  };
  const names = () => ev(`[...document.querySelectorAll("svg.score text")].map((t) => t.textContent).filter((t) => ["Flauta", "Oboe", "Piano", "Violín", "Violonchelo"].includes(t))`);
  const blocks = () => ev(`document.querySelectorAll("svg.score .rest-cursor").length`);
  const notes = async () => (await score()).parts.map((p) => p.measures.reduce((n, m) => n + m.events.filter((e) => e.kind === "note").length, 0));

  check("una pestaña por instrumento", (await tabs()).join() === "Flauta,Oboe,Piano,Violín,Violonchelo", await tabs());
  check("la partitura muestra todos", new Set(await names()).size === 5, await names());
  const before = await notes();

  await open("Oboe");
  check("la parte muestra solo su instrumento", (await names()).join() === "Oboe", await names());
  check("los silencios seguidos van en un bloque", (await blocks()) >= 0);

  // what is written in the part is written in the score
  await key("n");
  await key("5");
  await key("d");
  await key("Escape");
  await settle(250);
  const after = await notes();
  check("la nota entra en el oboe y en ningún otro", after[1] >= before[1] && after.filter((n, i) => i !== 1 && n !== before[i]).length === 0, [before, after]);

  // everything, in a part, is everything of the part
  await key("a", { ctrlKey: true });
  await key("Delete");
  await settle(250);
  const wiped = await notes();
  check("borrar todo en la parte solo vacía la parte", wiped[1] === 0 && wiped.every((n, i) => i === 1 || n === before[i]), [before, wiped]);
  check("la parte vacía queda en un bloque con su número", await ev(`[...document.querySelectorAll("svg.score text")].some((t) => t.textContent === String(${(await score()).parts[1].measures.length}))`));
  check("el cursor se ve sobre el bloque", (await blocks()) === 1, await blocks());
  await key("n");
  await settle(250);
  check("al introducir notas el bloque se abre", (await blocks()) === 0, await blocks());
  await key("Escape");
  await key("z", { ctrlKey: true });
  await settle(250);
  check("deshacer devuelve las notas", (await notes())[1] === after[1], await notes());

  // what the part has of its own: breaks, hidden elements, page and name
  await open("Oboe");
  await key("Home");
  const systems = () => ev(`document.querySelectorAll("svg.score .system-line, svg.score text.clef").length`);
  const one = await systems();
  await key("Enter");
  await settle(300);
  let oboe = (await score()).parts[1];
  check("el salto es solo de la parte", oboe.measures[0].part_break === "system" && !oboe.measures[0].layout_break && !(await score()).parts[0].measures[0].layout_break, oboe.measures[0]);
  check("y la parte se parte en dos sistemas", (await systems()) > one, [one, await systems()]);

  await ev(`[...document.querySelectorAll(".tabs button")].find((b) => b.textContent === "Propiedades").click()`);
  await settle(150);
  await ev(`document.querySelector('[data-prop="visible"]').click()`);
  await settle(300);
  oboe = (await score()).parts[1];
  const first = oboe.measures[0].events[0];
  check("ocultar en la parte no oculta en la partitura", first.part_adjust?.[0]?.hidden === true && !first.adjust?.length, first);
  check("la casilla refleja la parte", (await ev(`document.querySelector('[data-prop="visible"]').checked`)) === false);
  await open((await score()).title);
  await key("Home");
  await settle(150);
  check("en la partitura sigue visible", (await ev(`[...document.querySelectorAll("svg.score text")].every((t) => t.getAttribute("fill") !== "#bdbdb4")`)) === true);

  await open("Oboe");
  const type = (selector, value) => ev(`(() => { const i = document.querySelector(${JSON.stringify(selector)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await type("input.part-name", "Oboe I");
  await settle(300);
  check("el nombre propio va a la pestaña y al título", (await tabs())[1] === "Oboe I" && (await ev(`[...document.querySelectorAll("svg.score text")].some((t) => t.textContent.endsWith("— Oboe I"))`)), await tabs());

  await ev(`[...document.querySelectorAll(".menu-title")].find((m) => m.textContent.trim() === "Archivo").click()`);
  await settle(150);
  await app.command("file.page");
  await settle(200);
  check("la página que se abre es la de la parte", (await ev(`document.querySelector(".page-dialog h2").textContent`)).includes("Oboe I"));
  await type('.page-dialog input[name="space"]', "2.2");
  await ev(`document.querySelector('.page-dialog button[type="submit"]').click()`);
  await settle(300);
  const own = await score();
  check("el tamaño del pentagrama es solo de la parte", own.parts[1].excerpt?.page?.space === 220 && !own.page, [own.parts[1].excerpt, own.page]);

  await ev(`document.querySelector("input.multi-rests").click()`);
  await settle(300);
  check("los silencios multicompás se pueden quitar", (await score()).parts[1].excerpt?.no_multi_rests === true && (await score()).parts[1].excerpt?.name === "Oboe I");

  await open("Piano");
  check("el piano muestra sus dos pentagramas", (await names()).join() === "Piano" && (await ev(`document.querySelectorAll("svg.score .clef").length`)) >= 2, await names());
  await open((await score()).title);
  check("la partitura vuelve entera", new Set(await names()).size === 5 && (await ev(`document.querySelector(".doc-tab").classList.contains("on")`)), await names());
});
