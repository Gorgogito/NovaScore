// Tuning and capo of a fretted instrument.
import { uiTest, sleep } from "./driver.js";

uiTest("afinación y cejilla", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  await app.openPalettes(["Tablatura"]);
  await app.invoke("add_part", { name: "Guitarra", staves: ["treble"], program: 24, percussion: false, transpose: { diatonic: -7, chromatic: -12 }, tuning: [40, 45, 50, 55, 59, 64] });
  await app.invoke("remove_part", { part: 0 });
  await app.reload();
  // two notes by fret: the open sixth string and the second fret of the third
  await key("F2");
  for (let i = 0; i < 6; i++) await key("ArrowDown");
  await key("0");
  for (let i = 0; i < 3; i++) await key("ArrowUp");
  await key("2");
  await key("F2");
  await sleep(300);

  const midi = (p) => (p.octave + 1) * 12 + [0, 2, 4, 5, 7, 9, 11][p.step] + (p.alter ?? 0);
  const part = async () => (await app.score()).parts[0];
  const written = async () => (await part()).measures[0].events.filter((e) => e.kind === "note").map((e) => midi(e.pitches[0]));
  const frets = () => ev(`[...document.querySelectorAll('svg.score text[text-anchor="middle"][font-size="11"]')].map((t) => t.textContent).filter((t) => /^[0-9]+$/.test(t)).join()`);
  const sounding = async () => (await app.invoke("get_sounds")).sounds.map((s) => s.midi).join();
  const open = async () => {
    await app.palette("tab.setup");
    await sleep(200);
  };
  const pick = (name, value) => ev(`(() => { const s = document.querySelector('.guitar-dialog [name="${name}"]'); s.value = "${value}"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  const apply = async () => {
    await ev(`document.querySelector(".guitar-dialog .primary").click()`);
    await sleep(500);
  };

  check("las notas escritas por traste", (await written()).join() === "40,57", await written());
  const startFrets = await frets();
  const startSound = await sounding();

  await open();
  check("el diálogo muestra la afinación estándar", (await ev(`document.querySelector('.guitar-dialog [name="tuning"]').selectedOptions[0].textContent`)).startsWith("Estándar"));
  await pick("capo", 3);
  await apply();
  check("la cejilla queda en el instrumento", (await part()).capo === 3);
  check("notas y trastes no cambian", (await written()).join() === "40,57" && (await frets()) === startFrets, [await written(), await frets()]);
  check("suena tres semitonos más agudo", (await sounding()) === "43,60", [startSound, await sounding()]);
  check("la partitura lo dice", await ev(`document.querySelector("svg.score").textContent.includes("Cejilla en el traste 3")`));

  // drop D keeping the notes: the low E moves to the second fret
  await open();
  const k = await ev(`[...document.querySelectorAll('.guitar-dialog [name="tuning"] option')].find(o => o.textContent.startsWith("Drop D")).value`);
  await pick("tuning", k);
  await apply();
  check("drop D conserva las notas", (await written()).join() === "40,57" && (await part()).tuning[0] === 38, await written());
  check("y recalcula los trastes", (await frets()) !== startFrets && (await frets()).split(",")[0] === "2", await frets());
  await key("z", { ctrlKey: true });
  await sleep(400);
  check("se deshace de una vez", (await part()).tuning[0] === 40 && (await part()).capo === 3 && (await frets()) === startFrets);

  // drop D keeping the frets: the open string is now a D
  await open();
  await pick("tuning", k);
  await ev(`document.querySelector('.guitar-dialog [name="keep"]').click()`);
  await apply();
  check("conservando los trastes cambia la nota", (await written()).join() === "38,57" && (await frets()) === startFrets, [await written(), await frets()]);

  // a tuning of one's own, string by string
  await open();
  await pick("string6", 36);
  check("una cuerda cambiada pasa a personalizada", (await ev(`document.querySelector('.guitar-dialog [name="tuning"]').value`)) === "-1");
  await pick("capo", 0);
  await apply();
  check("la afinación propia se guarda", (await part()).tuning[0] === 36 && !(await part()).capo, await part().then((p) => [p.tuning, p.capo]));
  check("sin cejilla desaparece el texto", !(await ev(`document.querySelector("svg.score").textContent.includes("Cejilla")`)));
});
