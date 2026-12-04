// Moving, hiding and colouring elements by hand: the properties panel, the arrows and dragging.
import fs from "node:fs";
import path from "node:path";
import { ROOT, uiTest } from "./driver.js";

uiTest("ajustes a mano y propiedades", async (app, check) => {
  const { ev, score, key, click, settle } = app;
  const file = path.join(app.dir, "ajustes.musicxml");
  fs.copyFileSync(path.join(ROOT, "samples/colisiones.musicxml"), file);
  await app.start(file);

  const events = async (m) => (await score()).parts[0].measures[m].events;
  const how = async (m, i, of) => (await events(m))[i].adjust?.find((a) => a.of === of) ?? {};
  /** Place of the dynamic as drawn (the copy used to click is not it). */
  const dynamic = () => ev(`(() => { const t = [...document.querySelectorAll("svg.score text.dynamic")].find((e) => !e.closest(".mark-hits")); return [+t.getAttribute("x"), +t.getAttribute("y"), t.getAttribute("fill")]; })()`);
  /** Window coordinates of the middle of the click area of the first dynamic. */
  const hitOfDynamic = () => ev(`(() => { const d = [...document.querySelectorAll("svg.score text.dynamic")][0]; const x = +d.getAttribute("x") + 5, y = +d.getAttribute("y") - 6; const box = [...document.querySelectorAll("svg.score rect.mark-box")].find((r) => x >= +r.getAttribute("x") && x <= +r.getAttribute("x") + +r.getAttribute("width") && y >= +r.getAttribute("y") && y <= +r.getAttribute("y") + +r.getAttribute("height")); box.scrollIntoView({ block: "center" }); const r = box.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2, r.width / +box.getAttribute("width")]; })()`);
  const prop = async (name, value, event = "change") => {
    await ev(`(() => { const i = document.querySelector('[data-prop="${name}"]'); if (i.type === "checkbox") i.checked = ${JSON.stringify(value)}; else i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event(${JSON.stringify(event)}, { bubbles: true })); i.blur(); })()`);
    await settle(150);
  };

  await click('[data-tab="properties"]');
  const title = () => ev(`document.querySelector(".properties h3")?.textContent ?? ""`);
  check("el panel dice qué hay bajo el cursor", /Nota|Silencio/.test(await title()), await title());

  const before = await dynamic();
  let [x, y, scale] = await hitOfDynamic();
  await app.mouse([x, y]);
  check("al elegir la dinámica el panel la describe", /Dinámica ff/.test(await title()), await title());
  await key("ArrowUp");
  await key("ArrowRight", { ctrlKey: true });
  let a = await how(1, 0, "dynamic");
  check("las flechas la mueven (Ctrl, un espacio)", a.x === 10 && a.y === -1, a);
  check("y sigue elegida", /Dinámica/.test(await title()));
  const moved = await dynamic();
  check("se dibuja en su nuevo sitio", moved[0] === before[0] + 10 && moved[1] === before[1] - 1, [before, moved]);
  check("las notas no cambian", (await events(1))[0].pitches[0].octave === 3);

  await prop("y", "2");
  check("posición escrita en el panel", (await how(1, 0, "dynamic")).y === 20);
  await prop("color", "#cc0000");
  check("color", (await dynamic())[2] === "#cc0000", await dynamic());
  await prop("visible", false);
  check("oculta: se ve gris en pantalla", (await dynamic())[2] === "#bdbdb4", await dynamic());
  await click('[data-prop="reset"]');
  check("restablecer la deja como estaba", !(await events(1))[0].adjust && String(await dynamic()) === String(before), await dynamic());

  // dragging
  [x, y, scale] = await hitOfDynamic();
  for (const [type, px, py] of [["mousePressed", x, y], ["mouseMoved", x + 10, y + 5], ["mouseMoved", x + 30 * scale, y + 12 * scale], ["mouseReleased", x + 30 * scale, y + 12 * scale]])
    await app.send("Input.dispatchMouseEvent", { type, x: px, y: py, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  await settle(200);
  a = await how(1, 0, "dynamic");
  check("arrastrar la mueve lo arrastrado", Math.abs(a.x - 30) <= 1 && Math.abs(a.y - 12) <= 1, a);
  await app.command("edit.undo");
  check("deshacer", !(await events(1))[0].adjust);

  // a note: only visibility and colour
  await key("Escape"); await key("Home");
  await prop("color", "#0000cc");
  const first = await how(0, 0, "note");
  check("color de una nota", String(first.color) === "0,0,204", first);
  await prop("visible", false);
  check("nota oculta", (await how(0, 0, "note")).hidden === true);
  await prop("stem", "up");
  check("plica desde el panel", (await events(0))[0].stem === "up");
});
