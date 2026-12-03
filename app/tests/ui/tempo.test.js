// Tempo over time, including how long playback takes.
import { uiTest, sleep } from "./driver.js";

uiTest("cambios de tempo", async (app, check) => {
  const { ev, score, key, palette } = app;
  const marks = () => ev(`[...document.querySelectorAll("svg.score .tempo-mark")].map(t => t.textContent.slice(-3).replace(/[^0-9]/g, "")).join()`);
  const input = (sel) => ev(`document.querySelector(${JSON.stringify(sel)}).value`);
  const type = async (sel, v) => { await ev(`(() => { const i = document.querySelector(${JSON.stringify(sel)}); i.value = "${v}"; i.dispatchEvent(new Event("change", { bubbles: true })); i.blur(); })()`); await sleep(400); };
  const goto = async (m) => { await key("Home"); for (let i = 0; i < m; i++) await key("ArrowRight"); };
  /** Seconds from pressing play until it stops by itself. */
  const playTime = async () => {
    await key("Home");
    const t = Date.now();
    await ev(`document.querySelector('.topbar [data-command="play.toggle"]').click()`);
    await sleep(300);
    for (;;) { if (await ev(`document.querySelector('.topbar [data-command="play.toggle"]').textContent.includes("Reproducir")`)) return (Date.now() - t) / 1000; await sleep(100); if (Date.now() - t > 40000) return -1; }
  };
    await app.start();
    await app.openPalettes(["Tempo"]);
    // two whole notes, one per measure
    await key("n"); await key("7"); await key("c"); await key("d"); await key("Escape"); await key("5");
    await key("Home");
    await palette("tempo.set.60");
    let s = await score();
    check("la paleta al principio fija el tempo inicial, sin marca", s.tempo === 60 && !s.tempo_changes && (await marks()) === "");
    await type(".topbar input.tempo", 240);
    check("el campo de la barra cambia el inicial", (await score()).tempo === 240);
    const fast = await playTime();
    await goto(1);
    await palette("tempo.set.60");
    s = await score();
    check("en el compás 2 crea un cambio", s.tempo === 240 && s.tempo_changes?.length === 1 && s.tempo_changes[0].measure === 1 && s.tempo_changes[0].bpm === 60, JSON.stringify(s.tempo_changes));
    check("se dibujan el inicial y el cambio", (await marks()) === "240,60", await marks());
    check("la barra y la paleta muestran el tempo del cursor", (await input(".topbar input.tempo")) === "60" && await ev(`document.querySelector('.palettes [data-command="tempo.set.60"]').classList.contains("on")`));
    await goto(0); check("al volver muestra 240", (await input(".topbar input.tempo")) === "240" && (await input(".palette-extra input")) === "240");
    const slow = await playTime();
    console.log(`      reproducción: ${fast.toFixed(1)} s sin cambio, ${slow.toFixed(1)} s con ♩=60 en el compás 2 (teórico: +3 s)`);
    check("el cambio se oye en la duración", Math.abs(slow - fast - 3) < 0.7, `${fast} ${slow}`);
    await goto(1); await type(".topbar input.tempo", 72);
    s = await score(); check("el campo de la barra edita la marca en vigor", s.tempo === 240 && s.tempo_changes[0].bpm === 72);
    await type(".palette-extra input", 90); check("el campo de la paleta cambia en el cursor", (await score()).tempo_changes[0].bpm === 90);
    await palette("tempo.remove"); s = await score();
    check("quitar cambio de tempo", !s.tempo_changes && (await marks()) === "");
    check("sin cambio la orden queda inactiva", await ev(`document.querySelector('.palettes [data-command="tempo.remove"]').disabled`));
    await key("z", { ctrlKey: true }); check("deshacer lo recupera", (await score()).tempo_changes?.[0]?.bpm === 90);
    
});
