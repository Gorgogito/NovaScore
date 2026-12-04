// Ties, unsaved changes, the recovery copy and closing the window.
import fs from "node:fs";
import path from "node:path";
import { uiTest, sleep, NATIVE } from "./driver.js";

uiTest("cambios sin guardar y recuperación", async (app, check) => {
  const { ev, score, key } = app;
  const first = async () => (await score()).parts[0].measures[0].events[0];
  const press = async (text) => { await ev(`[...document.querySelectorAll("button")].filter(b => b.textContent.trim().startsWith(${JSON.stringify(text)})).pop().click()`); await sleep(500); };
  const dialog = () => ev(`[...document.querySelectorAll(".dialog h2")].map(h => h.textContent).join("|")`);
  const enterNote = async () => { await key("n"); await key("c"); await key("Escape"); await key("ArrowLeft"); };
  await app.start();
  check("arranque limpio sin diálogo", (await dialog()) === "");

  await enterNote();
  check("nota escrita", (await first()).kind === "note");
  await key("t");
  check("T pone la ligadura de prolongación", (await first()).tie === true);
  check("T no abre el editor de texto", !(await ev(`!!document.querySelector(".text-editor")`)));
  await key("t");
  check("T otra vez la quita", (await first()).tie === false);
  await key("t", { ctrlKey: true });
  check("Ctrl+T abre el editor de texto", await ev(`!!document.querySelector(".text-editor")`));
  await press("Cancelar");

  await ev(`window.dispatchEvent(new KeyboardEvent("keydown", { key: "n", ctrlKey: true, bubbles: true, cancelable: true }))`); await sleep(500);
  check("Nuevo con cambios pregunta", (await dialog()) === "Cambios sin guardar");
  await press("Cancelar");
  check("Cancelar conserva la partitura", (await dialog()) === "" && (await first()).kind === "note");
  await key("n", { ctrlKey: true });
  check("Ctrl+N también pregunta", (await dialog()) === "Cambios sin guardar");
  await press("Descartar");
  check("Descartar abre «Nueva partitura»", (await dialog()) === "Nueva partitura");
  await press("Cancelar");
  for (const [b, cid] of [["Abrir", "file.open"], ["Importar XML", "file.import.xml"], ["Importar MuseScore", "file.import.mscz"], ["Importar MIDI", "file.import.midi"], ["Importar audio", "file.import.audio"], ["Importar partitura impresa", "file.import.print"]]) {
    // File menu (its submenu opens on click)
    await ev(`[...document.querySelectorAll(".menu-title")].find(m => m.textContent === "Archivo").click()`); await sleep(150);
    if (cid.startsWith("file.import.")) { await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(m => m.querySelector(".menu-label").textContent === "Importar").click()`); await sleep(150); }
    await ev(`document.querySelector('.menu-popup [data-command="${cid}"]').click()`); await sleep(500);
    const d = await dialog();
    check(`«${b}» pregunta`, d === "Cambios sin guardar", d);
    if (d) await press("Cancelar");
  }

  await sleep(11000);
  check("se escribe la copia de recuperación", fs.existsSync(app.recoveryFile));

  await app.kill();
  check("la copia sobrevive a matar el proceso", fs.existsSync(app.recoveryFile));
  await app.start();
  check("al arrancar ofrece recuperar", (await dialog()) === "Recuperar trabajo sin guardar", await dialog());
  await press("Recuperar");
  check("recupera la nota", (await first()).kind === "note");
  check("queda marcado como sin guardar", await ev(`document.querySelector(".doc-tab").textContent.endsWith("•")`));

  await app.closeWindow();
  check("cerrar con cambios pregunta", !app.exited && (await dialog()) === "Cambios sin guardar");
  await press("Cancelar");
  check("cancelar deja la app abierta", !app.exited);
  await app.closeWindow();
  await ev(`[...document.querySelectorAll(".dialog button")].find(b => b.textContent === "Descartar").click()`).catch(() => {});
  await sleep(2000);
  check("descartar cierra la app", app.exited);
  check("y borra la copia", !fs.existsSync(app.recoveryFile));

  await app.start();
  check("sin copia no pregunta", (await dialog()) === "");
  await app.closeWindow();
  check("cerrar sin cambios cierra directamente", app.exited);

  if (!NATIVE) return;
  // Guardar desde el diálogo de cierre
  const out = path.join(app.dir, "guardado.nova");
  await app.start(null);
  await enterNote();
  await app.closeWindow();
  await ev(`setTimeout(() => [...document.querySelectorAll(".dialog button")].find(b => b.textContent === "Guardar").click(), 50)`);
  app.nativeDialog("Guardar como", ["-Path", path.resolve(out)]);
  await sleep(2500);
  check("Guardar escribe el archivo y cierra", app.exited && fs.existsSync(out));
  check("sin copia tras guardar", !fs.existsSync(app.recoveryFile));
});
