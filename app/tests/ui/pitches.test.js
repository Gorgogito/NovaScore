// Accidentals, enharmonic spelling and the notes of a chord.
import { uiTest } from "./driver.js";

uiTest("alteraciones, enarmonía y notas de un acorde", async (app, check) => {
  const { ev, score, key, palette } = app;
  const names = (e) => (e.kind === "note" ? e.pitches.map((p) => ["bb", "b", "", "#", "x"][p.alter + 2] + "CDEFGAB"[p.step] + p.octave).join(" ") : "-");
  const first = async () => names((await score()).parts[0].measures[0].events[0]);
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  // glyphs of the first chord's heads painted with the accent colour
  const accented = () => ev(`[...document.querySelectorAll("svg.score text")].filter((t) => t.textContent === "\ue0a4" && t.getAttribute("fill") === "var(--accent)").length`);
  /** Click on the head of the n-th note (from the bottom) of the first chord. */
  const clickHead = (n) => ev(`(() => {
    const heads = [...document.querySelectorAll("svg.score text")].filter((t) => t.textContent === "\ue0a4").sort((a, b) => +b.getAttribute("y") - +a.getAttribute("y"));
    const h = heads[${n}], svg = h.ownerSVGElement;
    const p = svg.createSVGPoint(); p.x = +h.getAttribute("x") + 5; p.y = +h.getAttribute("y");
    const c = p.matrixTransform(svg.getScreenCTM());
    document.elementFromPoint(c.x, c.y).dispatchEvent(new MouseEvent("mousedown", { bubbles: true, clientX: c.x, clientY: c.y }));
  })()`);

  await app.start();
  await app.openPalettes(["Alteraciones"]);
  await key("n");
  await key("c"); await key("E", { shiftKey: true }); await key("G", { shiftKey: true });
  await key("Escape"); await key("Home");
  check("acorde de partida", (await first()) === "C5 E5 G5", await first());
  check("sin elegir, el acorde entero resaltado", (await accented()) === 3, await accented());

  await clickHead(1);
  check("el clic en una cabeza elige esa nota", (await accented()) === 1 && (await status()).includes("elegida"), `${await accented()} ${await status()}`);
  await key("-");
  check("el bemol cambia solo la nota elegida", (await first()) === "C5 bE5 G5", await first());
  await key("-");
  check("otra vez vuelve a la armadura", (await first()) === "C5 E5 G5", await first());
  await palette("note.doubleSharp");
  check("doble sostenido", (await first()) === "C5 xE5 G5", await first());
  await palette("note.natural");
  await key("j");
  check("J cambia la enarmonía", (await first()) === "C5 bF5 G5", await first());
  await key("ArrowUp");
  check("la flecha mueve solo la elegida", (await first()) === "C5 F5 G5", await first());
  await key("ArrowUp", { altKey: true });
  await key("Delete");
  check("Alt+↑ pasa a la nota superior y Supr la quita", (await first()) === "C5 F5", await first());
  await key("z", { ctrlKey: true });
  check("deshacer la devuelve", (await first()) === "C5 F5 G5", await first());
  await key("ArrowRight"); await key("ArrowLeft");
  check("al volver, el acorde entero", (await accented()) === 3, await accented());
  await key("+");
  check("sin elegir, el sostenido va a todo el acorde", (await first()) === "#C5 #F5 #G5", await first());
  await key("ArrowDown", { altKey: true });
  await key("Delete");
  check("Alt+↓ elige la superior y Supr la quita", (await first()) === "#C5 #F5", await first());
  await key("Delete");
  check("sin nota elegida, Supr borra el acorde entero", (await first()) === "-", await first());
});
