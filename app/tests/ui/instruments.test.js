// Instruments of several staves.
import { uiTest, sleep } from "./driver.js";

uiTest("instrumentos de varios pentagramas", async (app, check) => {
  const { ev, score, key, click } = app;
  const shape = async () => (await score()).parts.map((p) => p.name + (p.joined ? "+" : "")).join("|");
  const cards = () => ev(`document.querySelectorAll(".instruments .inst").length`);
  const braces = () => ev(`document.querySelectorAll("svg.score text.brace").length`);
  const press = async (text) => { await ev(`[...document.querySelectorAll(".inst button.inst-staves")].find(b => b.textContent.includes(${JSON.stringify(text)})).click()`); await sleep(500); };
  const choose = async (sel, i, label) => { await ev(`(() => { const s = document.querySelectorAll(${JSON.stringify(sel)})[${i}]; s.value = [...s.options].find(o => o.textContent === ${JSON.stringify(label)}).value; s.dispatchEvent(new Event("change", { bubbles: true })); })()`); await sleep(600); };
  const clickStaff = async (y) => { await ev(`(() => { const r = [...document.querySelectorAll('svg.score rect[fill="transparent"]')].find(r => Math.abs(+r.getAttribute("y") - ${y}) < 0.5); const svg = r.ownerSVGElement; const p = svg.createSVGPoint(); p.x = +r.getAttribute("x") + 3; p.y = +r.getAttribute("y") + +r.getAttribute("height") / 2; const q = p.matrixTransform(svg.getScreenCTM()); r.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0, clientX: q.x, clientY: q.y, detail: 1 })); })()`); await sleep(400); };
    await app.start();
    await ev(`document.querySelector('[data-tab="instruments"]').click()`); await sleep(300);
    await choose(".inst-add select", 0, "Piano");
    await click(".inst-add button");
    let s = await score();
    check("añadir piano crea dos pentagramas unidos", (await shape()) === "Piano|Piano|Piano+" && s.parts[1].clef === "treble" && s.parts[2].clef === "bass", await shape());
    check("una tarjeta por instrumento y una llave por sistema", (await cards()) === 2 && (await braces()) > 0, `${await cards()} ${await braces()}`);
    await ev(`(() => { const i = document.querySelectorAll(".inst-name")[1]; i.value = "Clave"; i.dispatchEvent(new Event("change", { bubbles: true })); })()`); await sleep(500);
    await ev(`document.querySelectorAll(".inst-mix button")[2].click()`); await sleep(500);
    s = await score();
    check("nombre y silencio valen para los dos", (await shape()) === "Piano|Clave|Clave+" && s.parts[1].muted && s.parts[2].muted && !s.parts[0].muted, await shape());
    await choose(".inst > select:not(.tab-select)", 1, "Órgano");
    s = await score();
    check("cambiar de sonido cambia los dos pentagramas", s.parts[1].program === 19 && s.parts[2].program === 19 && s.parts[2].clef === "bass");
    check("un instrumento de dos pentagramas no ofrece tablatura", await ev(`document.querySelectorAll(".inst")[1].querySelectorAll("select").length === 2`));
    // the hit areas of the two staves do not overlap
    const rects = await ev(`[...document.querySelectorAll('svg.score rect[fill="transparent"]')].slice(0, 400).map(r => [+r.getAttribute("y"), +r.getAttribute("height")])`);
    const ys = [...new Map(rects.map((r) => [r[0], r[1]]))].sort((a, b) => a[0] - b[0]).slice(0, 3);
    check("las zonas de clic de los dos pentagramas no se pisan", Math.abs(ys[1][0] + ys[1][1] - ys[2][0]) < 0.5, JSON.stringify(ys));
    await clickStaff(ys[2][0]);
    await key("n"); await key("5"); await key("c"); await key("Escape");
    s = await score();
    check("se escribe en el pentagrama inferior", s.parts[2].measures[0].events[0].kind === "note" && s.parts[1].measures[0].events[0].kind === "rest");
    await press("Separar");
    check("separar deja tres instrumentos", (await shape()) === "Piano|Clave|Clave" && (await cards()) === 3 && (await braces()) === 0, await shape());
    await key("z", { ctrlKey: true });
    check("deshacer los vuelve a unir", (await shape()) === "Piano|Clave|Clave+" && (await cards()) === 2, await shape());
    await ev(`document.querySelectorAll(".inst-head button")[1].click()`); await sleep(500);
    check("quitar el instrumento quita sus dos pentagramas", (await shape()) === "Piano" && (await cards()) === 1, await shape());
    await choose(".inst-add select", 0, "Violonchelo"); await click(".inst-add button");
    await press("Unir");
    s = await score();
    check("unir al de arriba toma su nombre y sonido", (await shape()) === "Piano|Piano+" && s.parts[1].program === 0 && s.parts[1].clef === "bass" && (await braces()) > 0, await shape());
    
});
