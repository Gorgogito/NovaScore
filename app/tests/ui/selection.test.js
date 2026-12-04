// General selection with keyboard and mouse.
import { uiTest, sleep } from "./driver.js";

uiTest("selección", async (app, check) => {
  const { ev, score, key, mouse } = app;
  const ctrl = { ctrlKey: true }, shift = { shiftKey: true };
  const CTRL = 2, SHIFT = 8;
  /** Centres of the noteheads, by staff (top first) and then left to right. */
  const heads = () => ev(`(() => { const all = [...document.querySelectorAll("svg.score > g text, svg.score g text")].filter(t => !t.closest(".mark-hits") && t.textContent === "\\uE0A4").map(t => { const r = t.getBoundingClientRect(); const s = t.ownerSVGElement.getScreenCTM(); return [t.x.baseVal[0].value * s.a + s.e + 5, t.y.baseVal[0].value * s.d + s.f]; });
    all.sort((a, b) => a[1] - b[1]); const staves = []; for (const p of all) { const st = staves.find(s => Math.abs(s[0][1] - p[1]) < 40); if (st) st.push(p); else staves.push([p]); } return staves.map(s => s.sort((a, b) => a[0] - b[0])); })()`);
  const centre = (sel, i = 0) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${i}]; if (!e) return null; const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const notesOf = (s, p, m) => s.parts[p].measures[m].events.filter((e) => e.kind === "note");
  const count = (s) => s.parts.reduce((n, p, i) => n + p.measures.reduce((k, _, m) => k + notesOf(s, i, m).length, 0), 0);
  const midi = (e) => [0, 2, 4, 5, 7, 9, 11][e.pitches[0].step] + e.pitches[0].alter + 12 * (e.pitches[0].octave + 1);
  const pitches = (s) => s.parts.flatMap((p) => p.measures.flatMap((m) => m.events.filter((e) => e.kind === "note").map(midi)));
  await app.start();
  await app.openPalettes(["Dinámicas", "Líneas"]);
  const tab = (t) => ev(`document.querySelector('[data-tab="${t}"]').click()`);

  // two instruments, C D E F in the first measure of each and G in the second
  await tab("instruments"); await sleep(300);
  await ev(`document.querySelector(".inst-add button").click()`); await sleep(500);
  const write = async (p) => { await tab("instruments"); await sleep(200); await ev(`document.querySelectorAll(".inst .inst-head")[${p}].click()`); await sleep(200); for (const k of ["n", "5", "c", "d", "e", "f", "g", "Escape"]) await key(k); };
  await write(0);
  // the cursor is left in measure 2: go back to the start before writing the second part
  for (let i = 0; i < 8; i++) await key("ArrowLeft");
  await write(1);
  // an octave down, so the second part's notes sit on its own staff
  for (let i = 0; i < 8; i++) await key("ArrowLeft");
  const before = pitches(await score()).slice(5);
  await key("End", shift); await key("ArrowDown", ctrl);
  check("Mayús+Fin y Ctrl+↓ bajan una octava solo ese instrumento", JSON.stringify(pitches(await score()).slice(5)) === JSON.stringify(before.map((m) => m - 12)) && pitches(await score()).slice(0, 5).every((m) => m >= 72), pitches(await score()).join());
  await key("Escape");
  await tab("palettes"); await sleep(300);
  let s = await score();
  check("preparación: dos partes con 5 notas", s.parts.length === 2 && count(s) === 10, count(s));

  await key("a", ctrl);
  check("Ctrl+A lo dice en la barra", /Selección: \d+ elementos .* 2 instrumentos/.test(await status()), await status());
  await key("ArrowUp");
  check("↑ transpone todo", JSON.stringify(pitches(await score())) === JSON.stringify(pitches(s).map((m) => m + 1)), pitches(await score()));
  await key("z", ctrl);
  check("un solo deshacer", JSON.stringify(pitches(await score())) === JSON.stringify(pitches(s)));
  await key("a", ctrl); await key("Delete");
  check("Ctrl+A y Supr dejan todo en silencio", count(await score()) === 0);
  check("compases de silencio entero", (await score()).parts.every((p) => p.measures.every((m) => m.events.length === 1)));
  await key("z", ctrl);
  check("deshacer lo recupera de una vez", count(await score()) === 10);
  await key("Escape");

  // Shift+click across instruments
  let h = await heads();
  await mouse(h[0][0]); await mouse(h[1][1], SHIFT);
  await key("S", shift);
  s = await score();
  const stac = (p) => notesOf(s, p, 0).map((e) => !!e.articulations?.includes("staccato"));
  check("Mayús+clic entre pentagramas: staccato en las dos partes", [0, 1].every((p) => JSON.stringify(stac(p)) === "[true,true,false,false]"), JSON.stringify([stac(0), stac(1)]));
  await key("s");
  s = await score();
  check("S pone una ligadura por instrumento", s.parts.every((p) => p.spanners?.length === 1 && p.spanners[0].kind === "slur" && p.spanners[0].end.tick === 480), JSON.stringify(s.parts.map((p) => p.spanners)));
  await key("s");
  check("S otra vez las quita", (await score()).parts.every((p) => !p.spanners?.length));
  await key("<"); await ev(`document.querySelector('.palettes [data-command="mark.dynamic.p"]').click()`); await sleep(400);
  s = await score();
  check("regulador y dinámica en las dos partes", s.parts.every((p) => p.spanners?.[0]?.kind === "crescendo" && p.measures[0].events[0].dynamic === "p"), JSON.stringify(s.parts.map((p) => [p.spanners, p.measures[0].events[0].dynamic])));
  await ev(`document.querySelector('.palettes [data-command="mark.remove"]').click()`); await sleep(400);
  check("Quitar expresión en las dos partes", (await score()).parts.every((p) => !p.spanners?.length));
  await key("Escape");

  // Ctrl+click: two separate notes
  h = await heads();
  await mouse(h[0][0]); await mouse(h[0][2], CTRL); await mouse(h[1][3], CTRL);
  check("Ctrl+clic reúne 3 notas", /3 elementos/.test(await status()), await status());
  await mouse(h[0][2], CTRL);
  check("Ctrl+clic otra vez la quita", /2 elementos/.test(await status()), await status());
  await key("Delete");
  s = await score();
  check("Supr borra solo las elegidas", JSON.stringify([notesOf(s, 0, 0).map((e) => e.start), notesOf(s, 1, 0).map((e) => e.start)]) === "[[480,960,1440],[0,480,960]]", JSON.stringify([notesOf(s, 0, 0).map((e) => e.start), notesOf(s, 1, 0).map((e) => e.start)]));
  await key("z", ctrl); await key("Escape");

  // double click selects the measure of that instrument
  h = await heads();
  await mouse(h[1][1], 0, 2);
  check("doble clic selecciona el compás", /4 elementos en 1 compás y 1 instrumento/.test(await status()), await status());
  await key("Delete");
  s = await score();
  check("Supr vacía ese compás y nada más", notesOf(s, 1, 0).length === 0 && notesOf(s, 0, 0).length === 4 && notesOf(s, 1, 1).length === 1);
  await key("z", ctrl); await key("Escape");

  // Shift+Down extends by a staff, Shift+End to the end
  h = await heads();
  await mouse(h[0][0]); await key("ArrowDown", shift);
  check("Mayús+↓ añade el pentagrama de abajo", /2 elementos en 1 compás y 2 instrumentos/.test(await status()), await status());
  await key("End", shift);
  check("Mayús+Fin llega al final", /en \d\d compases y 2 instrumentos/.test(await status()), await status());
  await key("Escape");

  // marks: click and delete
  h = await heads();
  await mouse(h[0][0]); await key("ArrowRight", shift); await key("s"); await key("Escape");
  await mouse(h[0][0]); await key("<"); await key("Escape");
  await mouse(h[0][2]); await ev(`document.querySelector('.palettes [data-command="mark.dynamic.mf"]').click()`); await sleep(300);
  await key("t", ctrl);
  await ev(`(() => { const i = document.querySelector(".text-editor input"); i.value = "dolce"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`); await sleep(400);
  s = await score();
  check("preparación: ligadura, regulador o dinámica y texto", s.parts[0].spanners?.length >= 1 && s.parts[0].measures[0].events[2].dynamic === "mf" && s.parts[0].measures[0].events[2].text === "dolce", JSON.stringify([s.parts[0].spanners, s.parts[0].measures[0].events[2]]));
  const spanners = s.parts[0].spanners.length;
  const onPath = (i) => ev(`(() => { const p = document.querySelectorAll(".mark-line")[${i}].querySelector("path"); const q = p.getPointAtLength(p.getTotalLength() / 2); const m = p.getScreenCTM(); return [q.x * m.a + m.e, q.y * m.d + m.f]; })()`);
  await mouse(await onPath(0));
  check("clic en una ligadura o línea la selecciona", /seleccionad[oa]: .*Supr/.test(await status()), await status());
  await key("Delete");
  s = await score();
  check("Supr la borra, y solo eso", (s.parts[0].spanners?.length ?? 0) === spanners - 1 && notesOf(s, 0, 0).length === 4, JSON.stringify(s.parts[0].spanners));
  await key("z", ctrl);
  check("deshacer la devuelve", (await score()).parts[0].spanners.length === spanners);
  // the boxes over the third note: its dynamic and its text
  const boxAt = (x) => ev(`(() => { const r = [...document.querySelectorAll(".mark-box")].map(e => e.getBoundingClientRect()).find(r => Math.abs(r.x + r.width / 2 - ${x}) < 30); return r ? [r.x + r.width / 2, r.y + r.height / 2] : null; })()`);
  const third = (await heads())[0][2][0];
  await mouse(await boxAt(third));
  const first = await status();
  await key("Delete");
  await mouse(await boxAt(third));
  await key("Backspace");
  s = await score();
  check("dinámica y texto se borran con clic y Supr", !s.parts[0].measures[0].events[2].dynamic && !s.parts[0].measures[0].events[2].text && notesOf(s, 0, 0).length === 4, first + " " + JSON.stringify(s.parts[0].measures[0].events[2]));
  await key("n");
  check("en entrada de notas las marcas no capturan el ratón", await ev(`getComputedStyle(document.querySelector(".mark-hits")).display === "none"`));
  await key("Escape");

  await key("a", ctrl);
});
