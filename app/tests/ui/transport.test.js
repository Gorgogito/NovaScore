// Playback options: loop over the selected measures, speed, metronome and count-in.
import { uiTest, sleep } from "./driver.js";

uiTest("bucle, velocidad, metrónomo y cuenta previa", async (app, check) => {
  const { ev, key } = app;
  const button = (id) => `.topbar [data-command="${id}"]`;
  const on = (id) => ev(`document.querySelector('${button(id)}').classList.contains("on")`);
  const playingNow = () => ev(`document.querySelector('${button("play.toggle")}').textContent.includes("Parar")`);
  // a real click, as the user's: audio only starts from one
  const press = async (id) => app.mouse(await ev(`(() => { const r = document.querySelector('${button(id)}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`));
  const speed = async (n) => { await ev(`(() => { const s = document.querySelector(".topbar select.speed"); s.value = "play.speed.${n}"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`); await sleep(300); };
  /** Seconds until playback stops by itself, or -1 if it is still going at the limit. */
  const untilStop = async (limit) => {
    const t = Date.now();
    while (Date.now() - t < limit * 1000) {
      if (!(await playingNow())) return (Date.now() - t) / 1000;
      await sleep(100);
    }
    return -1;
  };
  await app.start();
  // nothing may lie over these buttons (the glyphs of the note bar below are far taller than their boxes)
  for (const id of ["play.rewind", "play.toggle", "play.loop", "play.metronome", "play.countIn"]) {
    const free = await ev(`(() => { const b = document.querySelector('${button(id)}'); const r = b.getBoundingClientRect(); return [0.2, 0.5, 0.8].every((x) => [0.2, 0.5, 0.9].every((y) => b.contains(document.elementFromPoint(r.x + r.width * x, r.y + r.height * y)))); })()`);
    check(`el botón ${id} recibe sus clics`, free);
  }
  // one measure with a whole note at 240: one second
  await key("n"); await key("7"); await key("c"); await key("Escape");
  await app.invoke("set_tempo_at", { measure: 0, tick: 0, bpm: 240 });
  await app.reload();
  await key("Home");
  await press("play.toggle");
  const normal = await untilStop(20);
  check("la reproducción termina sola", normal > 0, normal);

  await speed(50);
  check("la barra dice la velocidad", (await ev(`document.querySelector(".topbar select.speed option").textContent`)) === "50 %");
  await key("Home");
  await press("play.toggle");
  const slow = await untilStop(30);
  check("a la mitad tarda más", slow > normal * 1.5, `${normal} ${slow}`);
  await speed(100);

  await key("Home");
  await press("play.countIn");
  check("la cuenta previa queda marcada", await on("play.countIn"));
  await press("play.toggle");
  const counted = await untilStop(30);
  check("la cuenta previa añade un compás", counted > normal + 0.6, `${normal} ${counted}`);
  await press("play.countIn");

  await press("play.metronome");
  check("el metrónomo queda marcado", await on("play.metronome"));

  // the first measure over and over
  await key("Home");
  await ev(`document.querySelector('[data-command="select.measure"]')?.click()`);
  await press("play.loop");
  await ev(`document.querySelector('.topbar [data-command="play.toggle"]').blur()`);
  await press("play.toggle");
  check("en bucle sigue sonando", (await untilStop(normal * 3 + 2)) === -1);
  await press("play.metronome");
  check("se puede quitar el metrónomo sonando", (await playingNow()) && !(await on("play.metronome")));
  await press("play.toggle");
  check("parar detiene el bucle", !(await playingNow()));
  await press("play.loop");
  check("el bucle se quita", !(await on("play.loop")));
});
