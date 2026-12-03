// Clefs and clef changes.
import { uiTest, sleep } from "./driver.js";

uiTest("cambios de clave", async (app, check) => {
  const { ev, score, key, palette } = app;
  const cp = (c) => c.codePointAt(0).toString(16);
  const heads = () => ev(`[...document.querySelectorAll("svg.score text.clef")].map(t => t.textContent.codePointAt(0).toString(16) + (t.classList.contains("clef-change") ? "*" : "")).join()`);
  const on = (id) => ev(`document.querySelector('.palettes [data-command="${id}"]').classList.contains("on")`);
  const goto = async (m) => { await key("Home"); for (let i = 0; i < m; i++) await key("ArrowRight"); };
  const noteY = () => ev(`[...document.querySelectorAll("svg.score text")].filter(t => t.textContent.codePointAt(0) === 0xe0a4).map(t => +t.getAttribute("y")).join()`);
  /** Click on the staff, `dy` pixels (SVG units) below the top line, at the given hit area. */
  const clickStaff = async (k, dy) => {
    await ev(`(() => { const r = [...document.querySelectorAll('svg.score rect[fill="transparent"]')][${k}]; const svg = r.ownerSVGElement; const p = svg.createSVGPoint(); p.x = +r.getAttribute("x") + 3; p.y = +r.getAttribute("y") + 34 + ${dy}; const q = p.matrixTransform(svg.getScreenCTM()); r.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, clientX: q.x, clientY: q.y, detail: 1 })); window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true })); })()`);
    await sleep(500);
  };
    await app.start();
    await app.openPalettes(["Claves"]);
    // a C4 quarter on each of the four beats of measure 1
    await key("n"); await key("5"); for (let i = 0; i < 4; i++) await key("c"); await key("Escape");
    await key("Home");
    check("clave de sol al principio", (await heads()) === "e050,e050,e050" && await on("clef.set.treble"), await heads());
    const entered = JSON.stringify((await score()).parts[0].measures[0].events.map(e => e.pitches));
    const yTreble = (await noteY()).split(",").map(Number);
    await palette("clef.set.alto");
    let s = await score();
    check("al principio fija la clave inicial", s.parts[0].clef === "alto" && !s.parts[0].clef_changes, JSON.stringify(s.parts[0].clef_changes));
    check("se dibuja la clave de do y la paleta la marca", (await heads()) === "e05c,e05c,e05c" && await on("clef.set.alto"), await heads());
    const yAlto = (await noteY()).split(",").map(Number);
    check("las notas se redibujan sin cambiar de altura sonora", yTreble[0] - yAlto[0] > 20 && JSON.stringify(s.parts[0].measures[0].events.map(e => e.pitches)) === entered, `${yTreble[0]} ${yAlto[0]}`);
    await goto(2); await palette("clef.set.bass");
    s = await score();
    check("en el tercer pulso crea un cambio", s.parts[0].clef_changes?.[0]?.tick === 960 && s.parts[0].clef_changes[0].clef === "bass", JSON.stringify(s.parts[0].clef_changes));
    check("se dibuja la clave pequeña dentro del compás", (await heads()) === "e05c,e07c*,e062,e062", await heads());
    const y = (await noteY()).split(",").map(Number);
    check("solo las notas desde el cambio suben", y[0] === y[1] && y[2] === y[3] && y[1] - y[2] > 20, y.join());
    await goto(0); check("antes del cambio sigue marcada la de do", await on("clef.set.alto") && !(await on("clef.set.bass")));
    await goto(3); check("después, la de fa", await on("clef.set.bass"));
    await palette("clef.remove");
    check("quitar cambio de clave", !(await score()).parts[0].clef_changes && (await heads()) === "e05c,e05c,e05c", await heads());
    await key("z", { ctrlKey: true }); check("deshacer lo recupera", (await score()).parts[0].clef_changes?.length === 1);
    // entering by clicking on the middle line gives the note of the clef in force there
    await key("n"); await key("5");
    const sp = await ev(`(() => { const l = [...document.querySelectorAll("svg.score line")].filter(l => l.getAttribute("y1") === l.getAttribute("y2")).slice(0, 5).map(l => +l.getAttribute("y1")); return l[1] - l[0]; })()`);
    await clickStaff(3, 2 * sp);
    let p = (await score()).parts[0].measures[0].events[3].pitches[0];
    check("clic en la línea central bajo la clave de fa: re3", p.step === 1 && p.octave === 3, JSON.stringify(p));
    await clickStaff(0, 2 * sp);
    p = (await score()).parts[0].measures[0].events[0].pitches[0];
    check("clic en la línea central bajo la clave de do: do4", p.step === 0 && p.octave === 4, JSON.stringify(p));
    await key("Escape");
    
});
