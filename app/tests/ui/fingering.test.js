// Fingerings: typed over a note or a chord, drawn, removed and undone.
import { uiTest, sleep } from "./driver.js";

uiTest("digitaciones", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  await app.invoke("enter_note", { part: 0, voice: 0, measure: 0, start: 0, ticks: 480, step: 0, alter: 0, octave: 4 }).catch(() => {});
  await app.reload();
  const events = async () => (await app.score()).parts[0].measures[0].events.filter((e) => e.kind === "note");
  if (!(await events()).length) {
    await key("n");
    await key("c");
    await key("n");
    await sleep(300);
  }
  const box = () => ev(`!!document.querySelector(".finger-editor")`);
  const count = () => ev(`document.querySelectorAll("svg.score g.fingering text.finger").length`);
  const type = async (text) => {
    await ev(`(() => { const i = document.querySelector(".finger-editor input"); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
    await sleep(400);
  };
  await key("Home");
  await key("F", { ctrlKey: true, shiftKey: true });
  await sleep(300);
  check("Ctrl+Mayús+F abre el editor de digitación", await box());
  await type("3");
  let e = await events();
  check("la nota lleva el dedo 3", JSON.stringify(e[0].fingers) === '["3"]', e[0]);
  check("se dibuja", (await count()) === 1, await count());
  await key("Home");
  await key("F", { ctrlKey: true, shiftKey: true });
  await sleep(300);
  await ev(`document.querySelector(".finger-editor button[title^='Quitar']")?.click()`);
  await sleep(400);
  e = await events();
  check("Quitar lo borra", !e[0].fingers, e[0]);
  await key("z", { ctrlKey: true });
  await sleep(400);
  e = await events();
  check("se deshace", JSON.stringify(e[0].fingers) === '["3"]', e[0]);
});
