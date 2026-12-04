// Stems and beams by hand, rehearsal marks, system and expression texts, measure numbers and gradual tempo changes.
import { uiTest } from "./driver.js";

uiTest("vigas, marcas, textos y tempo gradual", async (app, check) => {
  const { ev, score, invoke, key } = app;
  const events = async () => (await score()).parts[0].measures[0].events;
  const count = (selector) => ev(`document.querySelectorAll("svg.score ${selector}").length`);
  const textOf = (selector) => ev(`[...document.querySelectorAll("svg.score ${selector}")].map((e) => e.textContent).join("|")`);
  const stemDir = () => ev(`document.querySelector("[data-cursor-stem]")?.getAttribute("data-cursor-stem")`);
  /** Type in the floating text editor and press Enter. */
  const type = async (text) => {
    await ev(`(() => { const i = document.querySelector(".text-editor input"); i.value = ${JSON.stringify(text)}; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); })()`);
    await app.settle();
  };
  /** Menu Ver ▸ Números de compás ▸ one of them. */
  const numbering = async (kind) => {
    await ev(`[...document.querySelectorAll(".menu-title")].find((m) => m.textContent === "Ver").click()`);
    await app.settle();
    await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find((m) => m.querySelector(".menu-label").textContent === "Números de compás").click()`);
    await app.settle();
    await ev(`document.querySelector('.menu-popup [data-command="numbers.${kind}"]').click()`);
    await app.settle();
  };
  await app.start();
  await app.openPalettes(["Plicas y vigas", "Texto", "Tempo"]);
  await key("n"); await key("4");
  for (const k of ["c", "d", "e", "f", "g", "a", "b", "c"]) await key(k);
  await key("Escape"); await key("Home");

  const drawn = await stemDir();
  await key("x");
  check("X invierte la plica", (await events())[0].stem === (drawn === "up" ? "down" : "up") && (await stemDir()) !== drawn, { drawn, e: (await events())[0].stem });
  await app.palette("stem.auto");
  check("plica automática", !(await events())[0].stem && (await stemDir()) === drawn);

  await key("ArrowRight"); await key("ArrowRight");
  await app.palette("beam.mid");
  check("unir a la viga anterior", (await events())[2].beam === "mid");
  await app.palette("beam.none");
  check("sin viga", (await events())[2].beam === "none");
  await app.palette("beam.auto");
  check("viga automática", !(await events())[2].beam);

  await app.palette("text.rehearsal");
  check("la marca propone la letra", (await ev(`document.querySelector(".text-editor input").value`)) === "A");
  await type("A");
  check("marca de ensayo en su recuadro", (await score()).parts[0].measures[0].rehearsal === "A" && (await count(".rehearsal rect")) === 1);
  await app.palette("text.system");
  await type("Allegro");
  check("texto de sistema", (await events())[2].system_text === "Allegro" && (await textOf(".system-text")) === "Allegro");
  await app.palette("text.expression");
  await type("dolce");
  check("texto de expresión", (await events())[2].expression === "dolce" && (await textOf(".expression")) === "dolce");
  await key("z", { ctrlKey: true });
  check("deshacer en un paso", !(await events())[2].expression && (await count(".expression")) === 0);

  check("número en cada compás", (await count(".measure-number")) >= 4);
  await numbering("hidden");
  check("sin números", (await score()).numbering === "hidden" && (await count(".measure-number")) === 0);
  await numbering("all");
  check("otra vez todos", (await count(".measure-number")) >= 4);

  await key("Home");
  const tempos = async () => (await invoke("get_sounds")).tempos;
  check("tempo fijo", (await tempos()).length === 1);
  await key("End", { shiftKey: true });
  await app.palette("mark.line.ritardando");
  check("ritardando dibujado", (await textOf(".tempo-line")).startsWith("rit."), await textOf(".tempo-line"));
  const slowing = await tempos();
  check("y se oye cada vez más lento", slowing.length > 3 && slowing.at(-1)[1] < slowing[0][1], slowing);
});
