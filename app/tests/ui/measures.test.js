// Measure length, pick-up bar and barlines.
import { uiTest, sleep } from "./driver.js";

uiTest("compases y barras", async (app, check) => {
  const { ev, score, key, click, palette } = app;
  const status = () => ev(`document.querySelector(".status").textContent`);
  const numbers = () => ev(`[...document.querySelectorAll('svg.score text[font-size="10"]')].map(t => t.textContent).slice(0, 4).join("|")`);
  const setDialog = async (num, den) => { await ev(`(() => { const i = document.querySelector(".measure-dialog input.num"); i.value = "${num}"; i.dispatchEvent(new InputEvent("input", { bubbles: true })); const s = document.querySelector(".measure-dialog select.den"); s.value = "${den}"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`); await sleep(200); await click('.measure-dialog button[type="submit"]'); await sleep(400); };
    await app.start();
    await app.openPalettes(["Indicaciones de compás", "Barras de compás"]);
    await palette("measure.properties");
    check("la paleta abre «Propiedades del compás»", await ev(`document.querySelector(".measure-dialog h2")?.textContent === "Propiedades del compás"`));
    const before = JSON.stringify(await score());
    await key("c"); await key("Delete");
    check("con el diálogo abierto las teclas no editan", JSON.stringify(await score()) === before);
    await setDialog(1, 4);
    let s = await score();
    check("anacrusa de 1/4", s.measure_lengths?.[0]?.ticks === 480 && s.parts[0].measures[0].events.reduce((a, e) => a + e.ticks, 0) === 480, JSON.stringify(s.measure_lengths));
    check("la anacrusa no se numera", (await numbers()).startsWith("Piano||1|2") , await numbers());
    check("la barra de estado dice Anacrusa", (await status()).includes("Anacrusa"));
    check("posición 0.4", await ev(`document.querySelector(".position").textContent === "0.4"`), await ev(`document.querySelector(".position").textContent`));
    for (const k of ["n", "g", "c", "d", "e", "f", "Escape"]) await key(k);
    s = await score();
    check("al escribir se pasa de la anacrusa al compás 1", s.parts[0].measures[0].events[0].kind === "note" && s.parts[0].measures[1].events.filter(e => e.kind === "note").length === 4);
    check("compás 2 tras llenar el 1", (await status()).includes("Compás 2"), await status());
    await key("Home"); for (let i = 0; i < 5; i++) await key("ArrowRight");
    const m = (await ev(`document.querySelector(".status").textContent`)).match(/Compás (\d+)/)?.[1];
    await palette("barline.double");
    s = await score();
    check("barra doble en el compás seleccionado", s.barlines?.[0]?.kind === "double" && s.barlines[0].measure === Number(m), JSON.stringify(s.barlines) + " " + m);
    check("se dibuja y la paleta queda marcada", await ev(`!!document.querySelector('[data-barline="double"]') && document.querySelector('.palettes [data-command="barline.double"]').classList.contains("on")`));
    await palette("barline.dashed"); check("otra barra la sustituye", (await score()).barlines?.length === 1 && (await score()).barlines[0].kind === "dashed");
    await palette("barline.dashed"); check("otra vez la quita", !(await score()).barlines);
    await palette("barline.final"); await key("z", { ctrlKey: true }); check("deshacer quita la barra", !(await score()).barlines);
    await palette("measure.properties"); await click('.measure-dialog .actions button');
    s = await score(); check("«Según la indicación» en un compás normal no cambia nada", s.measure_lengths.length === 1);
    await palette("measure.properties"); await setDialog(5, 8);
    s = await score(); check("compás irregular de 5/8", s.measure_lengths.length === 2 && s.measure_lengths[1].ticks === 1200);
    await key("z", { ctrlKey: true }); check("deshacer devuelve la duración", (await score()).measure_lengths.length === 1);
    await palette("measure.properties"); await key("Escape"); check("Esc cierra el diálogo", await ev(`!document.querySelector(".measure-dialog")`));
    await palette("measure.properties"); await key("Escape");
    
});
