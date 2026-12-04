// Title and composer.
import { uiTest, sleep } from "./driver.js";

uiTest("título y compositor", async (app, check) => {
  const { ev, score, key, click } = app;
  const head = async () => { const s = await score(); return `${s.title} | ${s.composer}`; };
  const open = () => ev(`!!document.querySelector(".score-dialog")`);
  const menu = async () => {
    await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Archivo").click()`); await sleep(150);
    await click(`.menu-popup [data-command="file.properties"]`); await sleep(200);
  };
  const type = (name, v) => ev(`(() => { const i = document.querySelector('.score-dialog [name="${name}"]'); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
  const submit = async () => { await click(".score-dialog .primary"); await sleep(400); };
  const drawn = (cls) => ev(`document.querySelector("svg.score .${cls}")?.textContent ?? null`);
  const dirty = () => ev(`document.querySelector(".doc-tab").textContent.endsWith("•")`);

  await app.start();
  const before = await head();
  await menu();
  check("el menú abre las propiedades", await open());
  await submit();
  check("aceptar sin cambios no marca la partitura", !(await dirty()) && (await head()) === before, await head());
  await menu();
  await type("title", "  Op. 9: Nocturno  ");
  await type("composer", "F. Chopin");
  await submit();
  check("cambia título y compositor", (await head()) === "Op. 9: Nocturno | F. Chopin", await head());
  check("se dibujan", (await drawn("score-title")) === "Op. 9: Nocturno" && (await drawn("score-composer")) === "F. Chopin", await drawn("score-title"));
  check("la pestaña muestra el título nuevo", await ev(`document.querySelector(".doc-tab").textContent === "Op. 9: Nocturno •"`));
  await key("z", { ctrlKey: true });
  check("deshacer en un paso", (await head()) === before, await head());
  await key("y", { ctrlKey: true });
  await ev(`document.querySelector("svg.score .score-title").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }))`); await sleep(200);
  check("doble clic en el título abre el diálogo", await open());
  const now = JSON.stringify(await score());
  await key("c"); await key("Delete");
  check("con el diálogo abierto las teclas no editan", JSON.stringify(await score()) === now);
  await key("Escape");
  check("Esc lo cierra sin cambiar nada", !(await open()) && JSON.stringify(await score()) === now);
  await app.invoke("new_score", { title: "Nueva", composer: " Anónimo ", num: 3, den: 4, fifths: 0, measures: 2 });
  check("la partitura nueva admite compositor", (await head()) === "Nueva | Anónimo", await head());
});
