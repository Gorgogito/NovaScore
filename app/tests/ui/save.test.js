// Ctrl+S writes straight to the file of the score; «Guardar como» asks. The tests never reach a native dialog unless
// NOVA_UI_NATIVE is set, so a save that would ask is checked by its not having written anything.
import fs from "node:fs";
import path from "node:path";
import { uiTest, sleep, NATIVE } from "./driver.js";

uiTest("guardado directo", async (app, check) => {
  // started with a file on the command line: that is the file of the score
  await app.start();
  const file = (name) => path.join(app.dir, name);
  const started = file("one-staff.nova");
  const saved = (p) => JSON.parse(fs.readFileSync(p, "utf8"));
  const { ev, key } = app;
  const tab = () => ev(`document.querySelector(".doc-tab").title.split(String.fromCharCode(10))[0]`);
  const dirty = () => ev(`document.querySelector(".doc-tab").textContent.endsWith("•")`);
  const dialog = () => ev(`document.querySelector(".dialog h2")?.textContent ?? ""`);
  const press = async (text) => { await ev(`[...document.querySelectorAll(".dialog button")].find(b => b.textContent === ${JSON.stringify(text)}).click()`); await sleep(600); };
  const openRecent = async (label) => {
    await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Archivo").click()`); await sleep(150);
    await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === "Abrir reciente").click()`); await sleep(150);
    await ev(`[...document.querySelectorAll(".submenu .menu-item")].find(b => b.querySelector(".menu-label").textContent === ${JSON.stringify(label)}).click()`);
    await sleep(700);
  };
  const write = async (letter) => { await key("Home"); await key("n"); await key(letter); await key("Escape"); await key("Home"); };
  const step = (p) => saved(p).parts[0].measures[0].events[0].pitches?.[0].step;
  const ctrlS = async () => { await key("s", { ctrlKey: true }); await sleep(500); };

  check("la partitura de la línea de órdenes tiene archivo", path.resolve(await tab()) === path.resolve(started), await tab());
  await write("d");
  await ctrlS();
  check("Ctrl+S la escribe", !(await dirty()) && step(started) === 1, `${await dirty()} ${step(started)}`);

  const first = file("obra.nova");
  fs.copyFileSync(started, first);
  await app.invoke("export_mscz", { path: file("ajena.mscz") });
  for (const p of [first, file("ajena.mscz")]) await app.invoke("add_recent", { path: p });
  const before = fs.readFileSync(started, "utf8");
  await app.reload(); await sleep(500);
  check("al recargar la vista no se vuelve a asignar el archivo", (await tab()) === "Todavía sin archivo", await tab());

  await openRecent("obra.nova");
  check("al abrir un .nova la pestaña dice cuál es", (await tab()) === first, await tab());
  await write("e");
  check("hay cambios", await dirty());
  await ctrlS();
  check("Ctrl+S escribe en el mismo archivo", !(await dirty()) && step(first) === 2, step(first));
  check("sin dejar temporales", !fs.existsSync(first + ".guardando"));
  await write("g");
  await ctrlS();
  check("y otra vez", !(await dirty()) && step(first) === 4, step(first));
  check("sin tocar el de arranque", fs.readFileSync(started, "utf8") === before);

  const original = fs.readFileSync(file("ajena.mscz"));
  await openRecent("ajena.mscz");
  check("un .mscz no queda como archivo de guardado", (await tab()) === "Todavía sin archivo", await tab());
  await write("a");
  const nova = fs.readFileSync(first, "utf8");
  await ctrlS();
  check("Ctrl+S no toca el .mscz ni el .nova de antes", fs.readFileSync(file("ajena.mscz")).equals(original) && fs.readFileSync(first, "utf8") === nova && (await dirty()));
  if (NATIVE) {
    const r = app.nativeDialog("Guardar como", ["-Cancel"]);
    check("pregunta con el diálogo de Windows", /cancelado/.test(r), r);
    return;
  }

  // «Guardar» when closing writes to the file too
  await app.kill();
  fs.rmSync(app.recoveryFile, { force: true });
  await app.start(first);
  await write("b");
  await app.closeWindow();
  check("cerrar con cambios pregunta", (await dialog()) === "Cambios sin guardar", await dialog());
  await ev(`setTimeout(() => [...document.querySelectorAll(".dialog button")].find(b => b.textContent === "Guardar").click(), 50)`);
  await sleep(2500);
  check("Guardar escribe el archivo y cierra", app.exited && step(first) === 6, `${app.exited} ${step(first)}`);

  // a recovered score has no file: it must not land on the one given on the command line
  await app.start(first);
  await write("c");
  await sleep(11000);
  await app.kill();
  const kept = fs.readFileSync(first, "utf8");
  await app.start(first);
  check("ofrece recuperar", (await dialog()) === "Recuperar trabajo sin guardar", await dialog());
  await press("Recuperar");
  check("lo recuperado queda sin archivo", (await tab()) === "Todavía sin archivo", await tab());
  await ctrlS();
  check("y Ctrl+S no pisa el archivo", fs.readFileSync(first, "utf8") === kept);
});
