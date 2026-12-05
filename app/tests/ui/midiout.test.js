// Playing on a MIDI device. There is none to count on in the tests: a pretend one writes what it receives.
import { existsSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { uiTest, sleep } from "./driver.js";

const log = path.join(mkdtempSync(path.join(tmpdir(), "nova-midiout-")), "recibido.txt");
process.env.NOVASCORE_MIDI_OUT_LOG = log;
const NAME = "Registro de prueba";

uiTest("salida MIDI", async (app, check) => {
  const { ev, key } = app;
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  /** `[milliseconds, status, data1, data2]` of everything the device got. */
  const received = () => (existsSync(log) ? readFileSync(log, "utf8").trim().split("\n").filter(Boolean).map((l) => l.split(" ").map(Number)) : []);
  const notes = (list) => list.filter((m) => m[1] === 0x90 && m[3] > 0);
  const offs = (list, note) => list.filter((m) => m[1] === 0x80 && m[2] === note);
  const button = (id) => `.topbar [data-command="${id}"]`;
  const press = async (id) => app.mouse(await ev(`(() => { const r = document.querySelector('${button(id)}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`));
  const playingNow = () => ev(`document.querySelector('${button("play.toggle")}').textContent.includes("Parar")`);
  const untilStop = async () => {
    for (let i = 0; i < 300 && (await playingNow()); i++) await sleep(100);
  };
  const openMenu = async () => {
    await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Herramientas").click()`); await sleep(150);
    await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === "Salida MIDI").click()`); await sleep(150);
  };
  const items = () => ev(`[...document.querySelectorAll(".submenu .menu-item")].map(e => (e.querySelector(".tick").textContent ? "*" : "") + e.querySelector(".menu-label").textContent).join("|")`);
  const choose = async (label) => {
    await openMenu();
    await ev(`[...document.querySelectorAll(".submenu .menu-item")].find(e => e.querySelector(".menu-label").textContent === ${JSON.stringify(label)}).click()`);
    await sleep(500);
  };

  await app.start();
  await openMenu();
  const first = await items();
  check("sin elegir nada suena el sintetizador interno", first.startsWith("*Sonido interno") && first.includes(NAME), first);
  await ev(`document.body.click()`); await key("Escape");

  // four quarters at 120: one every half second
  await key("n"); await key("5"); for (const n of "cdef") await key(n); await key("Escape");
  await app.invoke("set_tempo_at", { measure: 0, tick: 0, bpm: 120 });
  await app.invoke("update_part", { part: 0, update: { pan: 20, program: 73 } });
  await app.reload();
  await choose(NAME);
  check("se elige el dispositivo", (await status()).includes(`Salida MIDI: ${NAME}`), await status());

  await key("Home");
  await press("play.toggle");
  await untilStop();
  await sleep(300);
  const got = received();
  check("llegan las notas", notes(got).map((m) => m[2]).join() === "72,74,76,77", notes(got));
  const gaps = notes(got).slice(1).map((m, i) => m[0] - notes(got)[i][0]);
  check("a su tiempo", gaps.length === 3 && gaps.every((g) => Math.abs(g - 500) < 40), gaps);
  check("cada una con su final", [72, 74, 76, 77].every((n) => offs(got, n).length === 1));
  const before = got.indexOf(notes(got)[0]);
  const setup = got.slice(0, before).map((m) => m.slice(1).join(" "));
  check("antes va el instrumento y el mezclador", setup.includes("192 73") && setup.includes("176 10 20") && setup.includes("176 7 100"), setup);

  // stopped in the middle of a note
  const mark = received().length;
  await key("Home");
  await press("play.toggle");
  await sleep(450);
  await press("play.toggle");
  await sleep(700);
  const cut = received().slice(mark);
  const played = notes(cut);
  check("al parar se suelta lo que sonaba y no llega más", played.length >= 1 && played.length < 4 && played.every((n) => offs(cut, n[2]).length === 1), cut);
  check("y el pedal y todas las notas", cut.some((m) => m[1] === 0xb0 && m[2] === 64 && m[3] === 0) && cut.some((m) => m[1] === 0xb0 && m[2] === 123), cut);

  // played to the end it stops by itself
  const whole = received().length;
  await key("Home");
  await press("play.toggle");
  await untilStop();
  check("la reproducción termina sola", !(await playingNow()) && notes(received().slice(whole)).length === 4);

  await app.reload();
  await openMenu();
  check("la elección se recuerda", (await items()).includes(`*${NAME}`), await items());
  await key("Escape");

  // back to the built-in sound: the device gets nothing
  await choose("Sonido interno");
  const silent = received().length;
  await key("Home");
  await press("play.toggle");
  await sleep(1200);
  await press("play.toggle");
  check("con el sonido interno el dispositivo no recibe nada", received().length === silent, received().slice(silent));

  // closing the window while playing must not leave a note held
  await choose(NAME);
  await key("Home");
  await press("play.toggle");
  await sleep(450);
  const open = received().length;
  const held = notes(received()).length > 0;
  await app.closeWindow();
  for (let i = 0; i < 50 && !app.exited; i++) await sleep(100);
  const last = received().slice(open);
  check("al cerrar la ventana se suelta lo que sonaba", held && app.exited && last.some((m) => m[1] === 0x80 || (m[1] === 0xb0 && m[2] === 123)), [app.exited, last]);
});
