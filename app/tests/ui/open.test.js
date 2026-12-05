// Opening any format and the list of recent files.
import fs from "node:fs";
import path from "node:path";
import { uiTest, sleep, ROOT, NATIVE } from "./driver.js";

uiTest("abrir cualquier formato y archivos recientes", async (app, check) => {
  const { ev, score, key, click } = app;
  await app.start();
  const title = async () => (await score()).title;
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const dirty = () => ev(`document.querySelector(".doc-tab").textContent.endsWith("•")`);
  const file = (name) => path.join(app.dir, name);
  const sample = (name) => path.join(ROOT, "samples", name);
  const openMenu = async () => {
    await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Archivo").click()`); await sleep(150);
    await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === "Abrir reciente").click()`); await sleep(150);
  };
  const entries = () => ev(`[...document.querySelectorAll(".submenu .menu-label")].map(e => e.textContent).join("|")`);
  const closeMenu = async () => { await key("Escape"); };
  const openRecent = async (label) => {
    await openMenu();
    await ev(`[...document.querySelectorAll(".submenu .menu-item")].find(b => b.querySelector(".menu-label").textContent === ${JSON.stringify(label)}).click()`);
    // the wait alone is not enough on a busy machine: also until the application has answered
    await app.settle(700);
  };

  await openMenu();
  check("sin recientes lo dice", (await entries()) === "Sin archivos recientes", await entries());
  await closeMenu();

  // one file of each kind (written by the app itself, from a sample)
  await app.invoke("open_score", { path: sample("duraciones.musicxml") });
  await app.invoke("save_score", { path: file("uno.nova") });
  await app.invoke("export_mscz", { path: file("dos.mscz") });
  await app.invoke("export_midi", { path: file("tres.mid") });
  fs.writeFileSync(file("roto.mscz"), "esto no es un zip");
  const all = [file("uno.nova"), file("dos.mscz"), file("tres.mid"), sample("alteraciones.musicxml"), file("roto.mscz"), sample("duraciones.musicxml")];
  for (const p of [...all].reverse()) await app.invoke("add_recent", { path: p });
  await app.invoke("new_score", { title: "Vacía", num: 4, den: 4, fifths: 0, measures: 2 });
  await app.reload();
  await sleep(500);

  await openMenu();
  check("la lista sale en orden", (await entries()) === "uno.nova|dos.mscz|tres.mid|alteraciones.musicxml|roto.mscz|duraciones.musicxml|Vaciar la lista", await entries());
  await closeMenu();

  await openRecent("uno.nova");
  check("abre .nova sin marcar cambios", (await title()) === "Duraciones" && !(await dirty()), `${await title()} ${await dirty()}`);
  await openRecent("alteraciones.musicxml");
  check("abre MusicXML sin marcar cambios", (await title()) === "Alteraciones" && !(await dirty()), await title());
  await openMenu();
  check("lo abierto pasa al principio", (await entries()).startsWith("alteraciones.musicxml|uno.nova|"), await entries());
  await closeMenu();
  await openRecent("dos.mscz");
  check("abre MuseScore", (await title()) === "Duraciones" && !(await dirty()), await title());
  await openRecent("tres.mid");
  check("un MIDI queda como cambios sin guardar", await dirty(), await status());
  await openRecent("uno.nova");
  check("con cambios, pregunta antes de abrir otro", await ev(`document.querySelector(".dialog h2")?.textContent === "Cambios sin guardar"`));
  await ev(`[...document.querySelectorAll(".dialog button")].find(b => b.textContent === "Descartar").click()`); await sleep(700);
  check("y al descartar lo abre", !(await dirty()));
  const before = JSON.stringify(await score());
  await openRecent("roto.mscz");
  check("un archivo roto avisa y no cambia nada", JSON.stringify(await score()) === before && !(await status()).startsWith("Abierto"), await status());

  // audio does not become a score straight away: it goes to the transcription dialog
  fs.writeFileSync(file("canto.wav"), "");
  await app.invoke("add_recent", { path: file("canto.wav") });
  await app.reload(); await sleep(500);
  const heading = () => ev(`document.querySelector(".dialog h2")?.textContent ?? ""`);
  await openRecent("canto.wav");
  check("un audio abre el diálogo de transcripción", /audio/i.test(await heading()), await heading());
  await ev(`[...document.querySelectorAll(".dialog button")].find(b => b.textContent === "Cancelar").click()`); await sleep(300);

  fs.rmSync(file("dos.mscz"));
  await app.reload(); await sleep(500);
  await openMenu();
  check("un archivo que ya no está no se ofrece", !(await entries()).includes("dos.mscz"), await entries());
  await click(`.submenu [data-command="file.recent.clear"]`); await sleep(300);
  await openMenu();
  check("vaciar la lista", (await entries()) === "Sin archivos recientes", await entries());
  await closeMenu();
  if (NATIVE) {
    await key("o", { ctrlKey: true }); await sleep(800);
    const r = app.nativeDialog("Abrir", ["-Cancel"]);
    check("Ctrl+O abre el diálogo de Windows", /cancelado/.test(r), r);
  }
});
