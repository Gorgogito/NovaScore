// Dragging a note head up or down.
import { uiTest, sleep } from "./driver.js";

uiTest("arrastrar notas", async (app, check) => {
  const { ev, score, key } = app;
  const names = (e) => (e.kind === "note" ? e.pitches.map((p) => ["bb", "b", "", "#", "x"][p.alter + 2] + "CDEFGAB"[p.step] + p.octave).join(" ") : "-");
  const bar = async () => (await score()).parts[0].measures[0].events.slice(0, 2).map(names).join(" | ");
  const ghosts = () => ev(`document.querySelectorAll("svg.score .drag-ghost").length`);
  /** Press on the n-th head (from left, then bottom), move `steps` lines and spaces and optionally release. */
  const drag = async (n, steps, { release = true, buttons = 1, mods = {} } = {}) => {
    await ev(`(() => {
      const heads = [...document.querySelectorAll("svg.score text")].filter((t) => t.textContent === "\ue0a4" && !t.closest(".drag-ghost"))
        .sort((a, b) => +a.getAttribute("x") - +b.getAttribute("x") || +b.getAttribute("y") - +a.getAttribute("y"));
      const h = heads[${n}], svg = h.ownerSVGElement;
      const at = (dy) => { const p = svg.createSVGPoint(); p.x = +h.getAttribute("x") + 5; p.y = +h.getAttribute("y") + dy; return p.matrixTransform(svg.getScreenCTM()); };
      const space = at(0).y - at(-1).y;
      // half the distance between two staff lines, from the lines themselves
      const ys = [...new Set([...svg.querySelectorAll("line")].filter((l) => l.getAttribute("y1") === l.getAttribute("y2") && +l.getAttribute("x2") - +l.getAttribute("x1") > 200).map((l) => +l.getAttribute("y1")))].sort((a, b) => a - b);
      const half = (ys[1] - ys[0]) / 2;
      const from = at(0), to = at(-(${steps}) * half);
      const o = { bubbles: true, cancelable: true, button: 0, clientX: from.x, ...${JSON.stringify(mods)} };
      document.elementFromPoint(from.x, from.y).dispatchEvent(new MouseEvent("mousedown", { ...o, buttons: 1, clientY: from.y }));
      window.dispatchEvent(new MouseEvent("mousemove", { ...o, buttons: ${buttons}, clientY: to.y }));
      window.__drop = () => window.dispatchEvent(new MouseEvent("mouseup", { ...o, clientY: to.y }));
    })()`);
    await sleep(80);
    if (release) { await ev(`window.__drop()`); await sleep(400); }
  };

  await app.start();
  await key("n"); await key("c"); await key("e"); await key("Escape"); await key("Home");
  check("notas de partida", (await bar()) === "C5 | E5", await bar());
  await drag(0, 3, { release: false });
  check("mientras se arrastra se ve dónde caería", (await ghosts()) === 1 && (await bar()) === "C5 | E5", `${await ghosts()} ${await bar()}`);
  await ev(`window.__drop()`); await sleep(400);
  check("al soltar sube tres grados", (await bar()) === "F5 | E5" && (await ghosts()) === 0, await bar());
  await key("z", { ctrlKey: true });
  check("deshacer en un paso", (await bar()) === "C5 | E5", await bar());
  await drag(1, -2);
  check("arrastrar hacia abajo otra nota", (await bar()) === "C5 | C5", await bar());
  await drag(0, 0);
  check("un clic sin mover no cambia nada", (await bar()) === "C5 | C5", await bar());
  await drag(0, 2, { release: false });
  await key("Escape");
  await ev(`window.__drop()`); await sleep(300);
  check("Esc cancela el arrastre", (await bar()) === "C5 | C5" && (await ghosts()) === 0, await bar());
  await drag(0, 2, { buttons: 0 });
  check("sin el botón pulsado no arrastra", (await bar()) === "C5 | C5", await bar());
  await drag(0, 2, { mods: { shiftKey: true } });
  check("con Mayús selecciona en vez de arrastrar", (await bar()) === "C5 | C5", await bar());

  // the key signature gives the accidental
  await app.invoke("set_fifths", { fifths: 1 });
  await app.reload(); await sleep(300);
  await drag(0, 3);
  check("toma la alteración de la armadura", (await bar()) === "#F5 | C5", await bar());

  // one note of a chord
  await key("Home");
  await key("n"); await key("g"); await key("Escape"); await key("Home"); await key("B", { shiftKey: true });
  check("acorde de partida", (await bar()).startsWith("G5 B5"), await bar());
  await drag(1, 1);
  check("en un acorde se mueve solo la arrastrada", (await bar()).startsWith("G5 C6"), await bar());
  await key("Delete");
  check("y queda elegida", (await bar()).startsWith("G5 |"), await bar());
  await key("z", { ctrlKey: true });
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  await drag(1, -3);
  check("no se puede soltar sobre otra nota del acorde", (await bar()).startsWith("G5 C6") && (await status()).startsWith("No se puede"), `${await bar()} ${await status()}`);
});
