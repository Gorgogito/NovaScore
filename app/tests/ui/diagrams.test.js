// Guitar chord diagrams: typed by hand, computed from the chord symbol, drawn and removed.
import { uiTest, sleep } from "./driver.js";

uiTest("diagramas de acordes", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  await app.invoke("add_part", { name: "Guitarra", staves: ["treble"], program: 25, percussion: false, transpose: { diatonic: -7, chromatic: -12 }, tuning: [40, 45, 50, 55, 59, 64] });
  await app.invoke("remove_part", { part: 0 });
  await app.invoke("set_chord", { measure: 0, tick: 0, text: "Am", view: null });
  await app.invoke("set_chord", { measure: 1, tick: 0, text: "F", view: null });
  await app.reload();
  const diagrams = async () => (await app.score()).diagrams ?? [];
  const count = () => ev(`document.querySelectorAll("svg.score g.fret-diagram").length`);
  const box = () => ev(`!!document.querySelector(".diagram-editor")`);
  const type = async (text) => {
    await ev(`(() => { const i = document.querySelector(".diagram-editor input"); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
    await sleep(400);
  };
  const status = () => ev(`document.querySelector(".status .grow").textContent`);

  await key("Home");
  await key("Shift+K").catch(() => {});
  if (!(await box())) await key("K", { shiftKey: true });
  await sleep(300);
  check("Mayús+K abre el editor del diagrama", await box());
  await type("auto");
  let d = await diagrams();
  check("«auto» calcula Am (x02210)", d.length === 1 && d[0].frets.join() === "-1,0,2,2,1,0", d);
  check("se dibuja", (await count()) === 1, await count());

  await key("ArrowRight");
  await key("ArrowRight");
  await key("ArrowRight");
  await key("ArrowRight");
  await key("Shift+K").catch(() => {});
  if (!(await box())) await key("K", { shiftKey: true });
  await type("133211");
  d = await diagrams();
  check("a mano: F con cejilla", d.length === 2 && d[1].barre?.fret === 1 && d[1].barre.to === 5, d);
  check("hay dos dibujados", (await count()) === 2);

  await key("Shift+K").catch(() => {});
  if (!(await box())) await key("K", { shiftKey: true });
  await type("12345");
  check("con cuerdas de menos, lo dice", (await status()).includes("6 cuerdas") && (await diagrams()).length === 2, await status());
  await ev(`document.querySelector(".diagram-editor button[title^='Quitar']")?.click()`);
  await sleep(400);
  check("Quitar lo borra", (await diagrams()).length === 1, await diagrams());
  await key("z", { ctrlKey: true });
  await sleep(400);
  check("se deshace", (await diagrams()).length === 2);
});
