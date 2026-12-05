// Concert pitch, instruments left out of the systems where they only rest, and instrument changes.
import { uiTest } from "./driver.js";

uiTest("altura de concierto, pentagramas vacíos y cambio de instrumento", async (app, check) => {
  const { ev, score, click, settle } = app;
  await app.start();
  /** Choose an order from a menu of the bar. */
  const menu = async (title, id) => {
    await ev(`[...document.querySelectorAll(".menu-title")].find((m) => m.textContent.trim() === ${JSON.stringify(title)}).click()`);
    await settle(100);
    await app.command(id);
  };
  const bb = { diatonic: -1, chromatic: -2 };
  await app.invoke("new_score", {
    title: "x", num: 4, den: 4, fifths: 0, measures: 40, groups: [],
    parts: [{ name: "Clarinete", staves: ["treble"], program: 71, transpose: bb }, { name: "Violín", staves: ["treble"], program: 40 }],
  });
  await app.reload();
  const count = (selector) => ev(`document.querySelectorAll("svg.score ${selector}").length`);
  const staffNames = () => ev(`[...document.querySelectorAll("svg.score text")].map((t) => t.textContent).filter((t) => t === "Violín" || t === "Clarinete").join("|")`);
  const keyGlyphs = () => ev(`[...document.querySelectorAll("svg.score text")].filter((t) => t.textContent === "\\uE262").length`);

  const transposed = await keyGlyphs();
  check("el clarinete lee su armadura", transposed >= 2, String(transposed));
  await menu("Ver", "view.concert");
  check("altura de concierto: sin armadura", (await score()).concert_pitch === true && (await keyGlyphs()) === 0, String(await keyGlyphs()));
  await menu("Ver", "view.concert");
  check("y de vuelta", !(await score()).concert_pitch && (await keyGlyphs()) === transposed);

  // only the violin plays (whole notes through several systems): the clarinet only rests everywhere
  await click('[data-tab="instruments"]');
  await ev(`document.querySelectorAll(".instruments .inst .inst-head")[1].click()`);
  await app.key("n");
  await app.key("7");
  for (let i = 0; i < 24; i++) await app.key("c");
  await app.key("Escape");
  await settle(200);
  const all = await staffNames();
  await menu("Ver", "view.hideEmpty");
  await settle(200);
  const hidden = await staffNames();
  check("se ocultan los pentagramas vacíos", (await score()).hide_empty === true && hidden.split("Clarinete").length < all.split("Clarinete").length, `${all} / ${hidden}`);
  check("el primer sistema los muestra todos", hidden.startsWith("Clarinete"), hidden);
  await menu("Ver", "view.hideFirst");
  await settle(200);
  check("o tampoco en el primero", (await staffNames()).startsWith("Violín"), await staffNames());
  await menu("Ver", "view.hideEmpty");
  await settle(200);
  check("vuelven al desactivarlo", (await staffNames()) === all, await staffNames());

  // the violinist takes a flute from the third measure on
  await ev(`document.querySelectorAll(".instruments .inst .inst-head")[1].click()`);
  await settle(100);
  for (let i = 0; i < 6; i++) await app.key("ArrowRight");
  await menu("Añadir", "instrument.change");
  await settle(200);
  await ev(`(() => { const s = document.querySelector('.instrument-change-dialog select'); s.value = [...s.options].find((o) => o.textContent === "Flauta").value; s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await click('.instrument-change-dialog button[type="submit"]');
  await settle(300);
  const changes = (await score()).parts[1].instrument_changes ?? [];
  check("cambio de instrumento", changes.length === 1 && changes[0].name === "Flauta" && changes[0].program === 73 && changes[0].measure > 0, JSON.stringify(changes));
  check("se escribe sobre el pentagrama", (await count(".instrument-change")) === 1);
  const programs = (await app.invoke("get_sounds")).programs;
  check("el sonido cambia al reproducir", programs.map((p) => p.program).join() === "40,73", JSON.stringify(programs));
  await menu("Añadir", "instrument.change");
  await settle(200);
  await click(".instrument-change-dialog .remove-change");
  await settle(300);
  check("quitar el cambio", !(await score()).parts[1].instrument_changes?.length);
});
