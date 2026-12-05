// Cross-staff notation: notes of one staff of the piano written on the other, with a beam between the two.
import { uiTest } from "./driver.js";

uiTest("notación cruzada", async (app, ok) => {
  const check = (what, pass, detail = "") => (pass || console.log("FALLA", what, JSON.stringify(detail)), ok(what, pass, detail));
  const { ev, score, key, settle } = app;
  await app.start(null); // the piano the application opens with
  const crosses = async () => (await score()).parts.map((p) => p.measures[0].events.filter((e) => e.kind === "note").map((e) => e.cross ?? 0).join(",")).join("|");
  /** Heights of the note heads, left to right. */
  const heads = () => ev(`[...document.querySelectorAll("svg.score text")].filter((t) => t.textContent === "\uE0A4" && !t.closest(".drag-ghost")).sort((a, b) => +a.getAttribute("x") - +b.getAttribute("x")).map((t) => +t.getAttribute("y"))`);
  const level = () => ev(`[...document.querySelectorAll("svg.score line")].filter((l) => l.getAttribute("stroke-width") === "5").map((l) => l.getAttribute("y1") === l.getAttribute("y2"))`);

  // four eighths on the upper staff
  await key("n");
  await key("4");
  for (const c of ["c", "d", "e", "f"]) await key(c);
  await key("Escape");
  await key("Home");
  await settle(200);
  const before = await heads();
  check("cuatro corcheas arriba", before.length === 4 && (await crosses()) === "0,0,0,0|", await crosses());
  await key("ArrowRight");
  await key("ArrowRight");
  await key("ArrowDown", { ctrlKey: true, shiftKey: true });
  await settle(200);
  check("la tercera pasa abajo", (await crosses()) === "0,0,1,0|", await crosses());
  const after = await heads();
  check("se dibuja en el otro pentagrama", after[2] > before[2] + 10 && after[0] === before[0], `${before} / ${after}`);
  const beams = await level();
  check("la viga del par cruzado queda horizontal", beams.length === 2 && beams[1], JSON.stringify(beams));
  check("sigue sonando igual", (await app.invoke("get_sounds")).sounds.length === 4);
  await key("ArrowUp", { ctrlKey: true, shiftKey: true });
  await settle(200);
  check("y vuelve", (await crosses()) === "0,0,0,0|" && JSON.stringify(await heads()) === JSON.stringify(before), await crosses());
  await key("ArrowUp", { ctrlKey: true, shiftKey: true });
  await settle(200);
  check("no hay pentagrama más arriba", (await crosses()) === "0,0,0,0|" && (await ev(`document.querySelector(".status .grow").textContent`)).startsWith("No se puede"));
  await key("ArrowDown", { ctrlKey: true, shiftKey: true });
  await settle(200);
  // picking it where it is drawn
  await key("Home");
  await ev(`document.querySelector("svg.score .cross-hit").dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }))`);
  await settle(200);
  await key("ArrowUp", { ctrlKey: true, shiftKey: true });
  await settle(200);
  check("se elige donde está dibujada", (await crosses()) === "0,0,0,0|", await crosses());
});
