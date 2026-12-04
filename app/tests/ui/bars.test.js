// Inserting and deleting measures from the keyboard and the menus.
import { uiTest, sleep } from "./driver.js";

uiTest("insertar y eliminar compases", async (app, check) => {
  const { ev, score, key } = app;
  const notes = async () => (await score()).parts[0].measures.map((m) => (m.events[0].kind === "note" ? m.events[0].pitches[0].step : "-")).join("");
  const count = async () => (await score()).parts[0].measures.length;
  const errors = () => ev(`window.__errors.length`);
  const menu = async (title, sub, id) => {
    await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === ${JSON.stringify(title)}).click()`); await sleep(150);
    if (sub) { await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === ${JSON.stringify(sub)}).click()`); await sleep(150); }
    await app.click(`.menu-popup [data-command="${id}"]`); await sleep(300);
  };
  await app.start();
  await ev(`window.__errors = []; addEventListener("error", (e) => window.__errors.push(String(e.message))); addEventListener("unhandledrejection", (e) => window.__errors.push(String(e.reason)))`);
  const start = await count();
  // a whole note in each of the first two measures: C D
  await key("n"); await key("7"); await key("c"); await key("d"); await key("Escape");
  await key("Home");
  await key("Insert");
  check("Insert añade un compás antes del cursor", (await count()) === start + 1 && (await notes()).startsWith("-01"), await notes());
  await menu("Añadir", "Compases", "measure.insertAfter");
  check("insertar después", (await notes()).startsWith("--01"), await notes());
  await key("Delete", { ctrlKey: true });
  check("el cursor queda en el compás que ocupa su sitio", (await count()) === start + 1 && (await notes()).startsWith("-01"), await notes());
  await key("Home");
  await key("Delete", { ctrlKey: true });
  check("Ctrl+Supr elimina el compás del cursor",(await count()) === start && (await notes()).startsWith("01"), await notes());
  await key("b", { ctrlKey: true });
  check("Ctrl+B añade al final", (await count()) === start + 1);
  // everything from the second measure to the end, with the cursor on the last one
  await key("ArrowRight");
  await key("End", { shiftKey: true });
  await menu("Editar", null, "measure.delete");
  check("eliminar la selección hasta el final", (await count()) === 1 && (await notes()) === "0", await notes());
  await key("Delete", { ctrlKey: true });
  check("el último compás no se puede eliminar", (await count()) === 1 && (await ev(`document.querySelector(".status .grow").textContent`)).includes("al menos un compás"));
  await key("z", { ctrlKey: true });
  check("deshacer recupera los compases", (await count()) === start + 1);
  await key("y", { ctrlKey: true });
  await key("z", { ctrlKey: true });
  check("sin errores en la interfaz", (await errors()) === 0 && !!(await ev(`!!document.querySelector("svg.score")`)), await ev(`window.__errors.join(" | ")`));
});
