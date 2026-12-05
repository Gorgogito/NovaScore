// Swing, pan and effects, and a SoundFont of the user's.
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { ROOT, uiTest, sleep } from "./driver.js";

uiTest("swing, panorama, efectos y SoundFont propio", async (app, check) => {
  const { ev, key } = app;
  const menu = async (title, sub, id) => {
    await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === ${JSON.stringify(title)}).click()`); await sleep(150);
    if (sub) { await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === ${JSON.stringify(sub)}).click()`); await sleep(150); }
    await app.click(`.menu-popup [data-command="${id}"]`); await sleep(300);
  };
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const button = (id) => `.topbar [data-command="${id}"]`;
  const press = async (id) => app.mouse(await ev(`(() => { const r = document.querySelector('${button(id)}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`));
  const playingNow = () => ev(`document.querySelector('${button("play.toggle")}').textContent.includes("Parar")`);
  /** Playback starts and ends by itself: the synthesizer is alive. */
  const plays = async () => {
    await key("Home");
    await press("play.toggle");
    const t = Date.now();
    while (Date.now() - t < 20000) {
      if (!(await playingNow())) return Date.now() - t > 300;
      await sleep(100);
    }
    return false;
  };

  await app.start();
  // two eighths
  await key("n"); await key("4"); await key("c"); await key("d"); await key("Escape");
  await key("Home");
  const starts = async () => (await app.invoke("get_sounds")).sounds.map((s) => s.start);
  check("sin swing las corcheas son iguales", (await starts()).join() === "0,240", await starts());
  await menu("Añadir", "Swing", "swing.240.66");
  check("el swing queda en la partitura", JSON.stringify((await app.score()).swing) === JSON.stringify([{ measure: 0, tick: 0, unit: 240, ratio: 66 }]), (await app.score()).swing);
  check("la segunda corchea suena más tarde", (await starts()).join() === "0,316", await starts());
  await menu("Añadir", "Swing", "swing.0.60");
  check("«Recto» lo quita", !(await app.score()).swing && (await starts()).join() === "0,240");
  await key("z", { ctrlKey: true });
  check("deshacer lo devuelve", (await starts()).join() === "0,316");

  await menu("Ver", null, "view.instruments");
  const slide = async (name, value) => { await ev(`(() => { const s = document.querySelector('input[data-mix="${name}"]'); s.value = "${value}"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`); await app.settle(200); };
  await slide("pan", 10); await slide("reverb", 80); await slide("chorus", 25);
  const part = (await app.score()).parts[0];
  check("panorama, reverb y coro quedan en el instrumento", part.pan === 10 && part.reverb === 80 && part.chorus === 25, [part.pan, part.reverb, part.chorus]);
  await ev(`document.querySelector('input[data-mix="pan"]').dispatchEvent(new MouseEvent("dblclick", { bubbles: true }))`); await app.settle(200);
  check("doble clic centra el panorama", (await app.score()).parts[0].pan === undefined);
  check("con ellos se sigue reproduciendo", await plays());

  // the SoundFont is remembered: put one and start again
  // not `app.reload`: it waits for «Sonidos cargados», and a SoundFont that fails says that instead
  const use = async (file) => {
    await ev(`localStorage.setItem("novascore.soundfont", ${JSON.stringify(file)}); window.__old = true; location.reload()`).catch(() => {});
    for (let i = 0; i < 300; i++) {
      if (await ev(`!window.__old && !!document.querySelector("svg.score") && /Sonidos cargados|No se pudo|Sonido no disponible/.test(document.querySelector(".status .grow").textContent)`).catch(() => false)) break;
      await sleep(200);
    }
    await sleep(1500);
  };
  const dir = mkdtempSync(path.join(tmpdir(), "nova-sf-"));
  const junk = path.join(dir, "roto.sf2");
  writeFileSync(junk, "esto no es un SoundFont");
  await use(junk);
  check("un archivo que no es SoundFont se avisa", (await status()).includes("roto.sf2"), await status());
  check("y suena el incluido", await plays());

  const damaged = path.join(dir, "danado.sf2");
  writeFileSync(damaged, Buffer.concat([Buffer.from("RIFF\x10\0\0\0sfbk", "binary"), Buffer.alloc(64, 7)]));
  await use(damaged);
  check("un SoundFont dañado se avisa", (await status()).includes("danado.sf2"), await status());
  check("y sigue sonando", await plays());

  // the bundled one stands for a SoundFont of the user's
  await use(path.join(ROOT, "app/public/soundfonts/MuseScore_General.sf3"));
  check("un SoundFont bueno no da avisos", !(await status()).includes("No se pudo"), await status());
  check("suena con él", await plays());
  await menu("Herramientas", null, "sound.soundfontDefault");
  check("se vuelve al incluido", (await ev(`localStorage.getItem("novascore.soundfont")`)) === "" && (await status()).includes("incluido"), await status());
  check("y sigue sonando después", await plays());
});
