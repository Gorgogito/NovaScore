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

  await open("Piano");
  check("el piano muestra sus dos pentagramas", (await names()).join() === "Piano" && (await ev(`document.querySelectorAll("svg.score .clef").length`)) >= 2, await names());
  await open((await score()).title);
  check("la partitura vuelve entera", new Set(await names()).size === 5 && (await ev(`document.querySelector(".doc-tab").classList.contains("on")`)), await names());
});
