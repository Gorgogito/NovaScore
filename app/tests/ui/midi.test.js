// Note entry from a MIDI keyboard. There is no device in the tests: the bytes are fed where the device's would arrive.
import { uiTest, sleep } from "./driver.js";

uiTest("entrada MIDI", async (app, check) => {
  const { ev, score, key } = app;
  const names = (e) => (e.kind === "note" ? e.pitches.map((p) => ["bb", "b", "", "#", "x"][p.alter + 2] + "CDEFGAB"[p.step] + p.octave).join(" ") : "-") + `/${e.ticks}${e.tie ? "_" : ""}`;
  const bar = async (m = 0) => (await score()).parts[0].measures[m].events.map(names).join(" | ");
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const on = (n) => [0x90, n, 90];
  const off = (n) => [0x80, n, 0];
  const send = async (...messages) => { await app.invoke("midi_simulate", { messages }); await sleep(500); };
  const play = (...notes) => send(...notes.map(on), ...notes.map(off));

  await app.start();
  const empty = await bar();
  await play(60);
  check("fuera de la entrada de notas no escribe", (await bar()) === empty && (await status()).startsWith("Pulsa N"), `${await bar()} ${await status()}`);
  await key("n");
  await send(on(60));
  check("se escribe al soltar, no al pulsar", (await bar()) === empty, await bar());
  await send(off(60));
  check("una tecla, una nota", (await bar()).startsWith("C4/480 | -"), await bar());
  await send(on(64), on(67), on(61), off(64), off(67), off(61));
  check("teclas a la vez forman un acorde", (await bar()).includes("| #C4 E4 G4/480"), await bar());
  await key("z", { ctrlKey: true });
  check("el acorde se deshace de una vez", (await bar()).startsWith("C4/480 | -"), await bar());
  // many notes at once, faster than they are written
  await send(...[62, 64, 65].flatMap((n) => [on(n), off(n)]));
  await sleep(500);
  check("una ráfaga se escribe en orden", (await bar()) === "C4/480 | D4/480 | E4/480 | F4/480", await bar());
  // a half note chord across the barline: every note on both sides
  await key("5"); await play(72); await play(72); await play(72);
  await key("6"); await play(60, 64);
  check("un acorde que cruza la barra se parte entero", (await bar(1)).endsWith("C4 E4/480_") && (await bar(2)).startsWith("C4 E4/480"), `${await bar(1)} || ${await bar(2)}`);

  await app.invoke("set_fifths", { fifths: -2 });
  await app.reload(); await sleep(300);
  await key("n");
  await key("5"); await play(70);
  check("la grafía sigue la armadura", (await bar()).startsWith("bB4/480"), await bar());

  await key("n");
  await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Herramientas").click()`); await sleep(150);
  await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === "Entrada MIDI").click()`); await sleep(150);
  const menu = await ev(`[...document.querySelectorAll(".submenu .menu-label")].map(e => e.textContent).join("|")`);
  console.log("menú Entrada MIDI:", menu);
  check("el menú lista los dispositivos o dice que no hay", menu.endsWith("Buscar dispositivos") && menu.split("|").length >= 2, menu);
  await ev(`document.querySelector('.submenu [data-command="midi.refresh"]').click()`); await sleep(500);
  check("buscar dispositivos lo dice", /MIDI/.test(await status()), await status());

  await key("n");
  await key("t", { ctrlKey: true }); await sleep(300);
  const before = JSON.stringify(await score());
  await play(60);
  check("escribiendo un texto, el teclado MIDI no toca la partitura", JSON.stringify(await score()) === before && (await ev(`!!document.querySelector(".text-editor")`)));
});
