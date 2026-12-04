// Note values from the 64th to the breve, double dots, and changing the value of a note.
import { uiTest } from "./driver.js";

uiTest("figuras, doble puntillo y cambio de duración", async (app, check) => {
  const { ev, score, key, command } = app;
  const bar = async (m) => (await score()).parts[0].measures[m].events.map((e) => `${e.kind === "note" ? "CDEFGAB"[e.pitches[0].step] : "-"}${e.ticks}${e.tie ? "_" : ""}`).join(" ");
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const dotsDrawn = () => ev(`[...document.querySelectorAll("svg.score text")].filter((t) => t.textContent === "\ue1e7").length`);
  await app.start();
  // a rest under the cursor is not changed outside note entry
  const before = JSON.stringify(await score());
  await key("4");
  check("fuera de la entrada, un silencio no cambia", JSON.stringify(await score()) === before);
  await key("n");
  await key("1"); await key("c");
  await key("2"); await key("d");
  check("semifusa y fusa", (await bar(0)).startsWith("C30 D60"), await bar(0));
  await key("5"); await key("."); await key("1");
  check("al pasar a semifusa se quita el puntillo que no cabe", await ev(`!document.querySelector('[data-command="note.dot"]').classList.contains("on")`));
  await key("Escape");
  await key("Home");
  // change the first note: 64th → quarter, taking the room of what follows
  await key("5");
  check("cambiar la duración de la nota seleccionada", (await bar(0)).startsWith("C480"), await bar(0));
  await key(".");
  check("el punto añade puntillo a la nota", (await bar(0)).startsWith("C720"), await bar(0));
  await command("note.doubleDot");
  check("doble puntillo", (await bar(0)).startsWith("C840"), await bar(0));
  check("se dibujan los dos puntillos de la nota", (await dotsDrawn()) >= 2, await dotsDrawn());
  await command("note.doubleDot");
  check("otra vez lo quita", (await bar(0)).startsWith("C480"), await bar(0));
  await key("8");
  check("cuadrada: dos redondas ligadas", (await bar(0)) === "C1920_" && (await bar(1)) === "C1920", `${await bar(0)} | ${await bar(1)}`);
  await key("z", { ctrlKey: true });
  check("deshacer en un paso", (await bar(0)).startsWith("C480") && (await bar(1)) === "-1920", await bar(1));
  await key("1"); await key(".");
  check("una semifusa no admite puntillo", (await status()).includes("demasiado corta") && (await bar(0)).startsWith("C30"), await status());
});
