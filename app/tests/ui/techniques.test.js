// Guitar techniques: bends, vibrato, palm mute, let ring, dead notes and harmonics.
import { existsSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { uiTest, sleep } from "./driver.js";

const log = path.join(mkdtempSync(path.join(tmpdir(), "nova-tecnicas-")), "recibido.txt");
process.env.NOVASCORE_MIDI_OUT_LOG = log;

uiTest("técnicas de guitarra", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  await app.openPalettes(["Tablatura"]);
  await app.invoke("add_part", { name: "Guitarra", staves: ["treble"], program: 25, percussion: false, transpose: { diatonic: -7, chromatic: -12 }, tuning: [40, 45, 50, 55, 59, 64] });
  await app.invoke("remove_part", { part: 0 });
  await app.invoke("set_tempo_at", { measure: 0, tick: 0, bpm: 120 });
  await app.reload();
  // four quarters by fret on the second string: 0, 7, 3, 1
  await key("F2");
  await key("ArrowDown");
  for (const f of "0731") {
    await key(f);
    await sleep(1000);
  }
  await key("F2");
  await sleep(300);

  const events = async () => (await app.score()).parts[0].measures[0].events.filter((e) => e.kind === "note");
  const midi = (p) => (p.octave + 1) * 12 + [0, 2, 4, 5, 7, 9, 11][p.step] + (p.alter ?? 0);
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const count = (selector) => ev(`document.querySelectorAll('svg.score ${selector}').length`);
  const numbers = () => ev(`[...document.querySelectorAll('svg.score text[text-anchor="middle"][font-size="11"]')].map((t) => t.textContent).join()`);
  const go = async (k) => {
    await key("Home");
    for (let i = 0; i < k; i++) await key("ArrowRight");
  };
  const use = async (id) => {
    await app.palette(id);
    await sleep(300);
  };
  check("las notas escritas", (await events()).map((e) => midi(e.pitches[0])).join() === "59,66,62,60", (await events()).map((e) => midi(e.pitches[0])));

  await go(0);
  await use("tab.release");
  check("bend y soltar pone el bending", (await events())[0].tech?.bend === 2 && (await events())[0].guitar.bend === "release", (await events())[0]);
  check("se dibuja la curva de subida y bajada", (await count("path.bend")) === 2, await count("path.bend"));

  // palm mute over a selection of two notes
  await go(1);
  await key("ArrowRight", { shiftKey: true });
  await use("tab.palmmute");
  const muted = (await events()).map((e) => !!e.guitar?.palm_mute).join();
  check("palm mute en la selección", muted === "false,true,true,false", muted);
  check("una sola «P.M.» para el pasaje", (await ev(`[...document.querySelectorAll("svg.score g.palm-mute text")].map((t) => t.textContent).join()`)) === "P.M.");

  // a harmonic where there is none is refused; on fret 7 the note moves to what sounds
  await go(2);
  await use("tab.harmonic");
  check("sin armónico en el traste 3, lo dice", (await status()).includes("5, 7, 12, 19 y 24"), await status());
  await go(1);
  await use("tab.harmonic");
  const second = (await events())[1];
  check("armónico del traste 7: la nota que suena", second.guitar.harmonic && midi(second.pitches[0]) === 78, second);
  check("la tablatura lo escribe como ⟨7⟩", (await numbers()).includes("⟨7⟩"), await numbers());

  await go(2);
  await use("tab.dead");
  check("nota muerta como ×", (await numbers()).split(",")[2] === "×", await numbers());
  await go(3);
  await use("tab.vibrato");
  await use("tab.letring");
  check("vibrato y let ring dibujados", (await count("path.vibrato")) === 1 && (await count("g.let-ring")) === 1);

  const sounds = (await app.invoke("get_sounds"));
  check("la reproducción mueve la rueda", sounds.bends.some((b) => b.cents === 200) && sounds.bends.some((b) => b.cents === 40), sounds.bends.length);
  check("la nota muerta es un golpe corto", sounds.sounds[2].ticks === 60, sounds.sounds[2]);

  // what a MIDI device receives
  await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Herramientas").click()`);
  await sleep(150);
  await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === "Salida MIDI").click()`);
  await sleep(150);
  await ev(`[...document.querySelectorAll(".submenu .menu-item")].find(e => e.querySelector(".menu-label").textContent === "Registro de prueba").click()`);
  await sleep(500);
  await key("Home");
  await ev(`(() => { window.dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true, cancelable: true })); })()`);
  await sleep(3500);
  const got = existsSync(log) ? readFileSync(log, "utf8").trim().split("\n").map((l) => l.split(" ").map(Number).slice(1).join(" ")) : [];
  const channel = sounds.channels[0];
  const rpn = got.indexOf(`${0xb0 | channel} 6 12`);
  check("al dispositivo llega el alcance de la rueda", rpn >= 0, got.slice(0, 20));
  check("y la rueda arriba antes de volver", got.some((m) => m.startsWith(`${0xe0 | channel} `) && Number(m.split(" ")[2]) > 64), got.length);

  await key("z", { ctrlKey: true });
  await sleep(400);
  check("se deshace", !(await events())[3].guitar?.let_ring);
});
