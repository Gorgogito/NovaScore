// Figured bass: typed over a note or a chord, drawn, removed and undone.
import { uiTest, sleep } from "./driver.js";

uiTest("bajo cifrado", async (app, check) => {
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
  const box = () => ev(`!!document.querySelector(".figure-editor")`);
  const count = () => ev(`document.querySelectorAll("svg.score g.figured-bass text").length`);
  const type = async (text) => {
    await ev(`(() => { const i = document.querySelector(".figure-editor input"); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
    await sleep(400);
  };
  await key("Home");
  await key("g", { ctrlKey: true });
  await sleep(300);
  check("Ctrl+G abre el editor de digitación", await box());
  await type("6 #4");
  let e = await events();
  check("la nota lleva 6 #4", e[0].figures === "6 #4", e[0]);
  check("se dibuja", (await count()) >= 3, await count());
  await key("Home");
  await key("g", { ctrlKey: true });
  await sleep(300);
  await ev(`document.querySelector(".figure-editor button[title^='Quitar']")?.click()`);
  await sleep(400);
  e = await events();
  check("Quitar lo borra", !e[0].figures, e[0]);
  await key("z", { ctrlKey: true });
  await sleep(400);
  e = await events();
  check("se deshace", e[0].figures === "6 #4", e[0]);
});
