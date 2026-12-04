// Fermatas, breath marks and caesuras: put, draw, hear and remove.
import { uiTest } from "./driver.js";

uiTest("calderones y respiraciones", async (app, check) => {
  const { ev, score, invoke, key } = app;
  const command = (id) => app.palette(id);
  const marks = async () => (await score()).parts[0].measures[0].events.map((e) => `${e.fermata ?? ""}/${e.breath ?? ""}`);
  const drawn = (kind) => ev(`document.querySelectorAll("svg.score text.${kind}").length`);
  await app.start();
  await app.openPalettes(["Calderones y respiraciones"]);
  await key("n");
  await key("5");
  for (const k of ["c", "d", "e"]) await key(k);
  await key("Escape");
  await key("Home");
  const tempos = async () => (await invoke("get_sounds")).tempos.length;
  check("sin marcas hay un solo tempo", (await tempos()) === 1, await tempos());
  await command("mark.hold.normal");
  check("calderón en la nota del cursor", (await marks())[0] === "normal/" && (await drawn("fermata")) === 1, await marks());
  check("al reproducir se detiene el pulso", (await tempos()) === 2, await tempos());
  await command("mark.hold.square");
  check("otro tipo sustituye al anterior", (await marks())[0] === "long/" && (await drawn("fermata")) === 1, await marks());
  await command("mark.hold.square");
  check("repetirlo lo quita", (await marks())[0] === "/" && (await drawn("fermata")) === 0, await marks());
  await key("ArrowRight", { shiftKey: true });
  await command("mark.hold.angled");
  check("sobre varias notas seleccionadas", (await marks()).slice(0, 2).join() === "short/,short/" && (await drawn("fermata")) === 2, await marks());
  await key("z", { ctrlKey: true });
  check("deshacer en un paso", (await drawn("fermata")) === 0, await marks());
  await key("Escape");
  await key("Home");
  await command("mark.hold.comma");
  check("respiración", (await marks())[0] === "/comma" && (await drawn("breath")) === 1, await marks());
  await command("mark.hold.caesura");
  check("la cesura sustituye a la respiración", (await marks())[0] === "/caesura" && (await drawn("breath")) === 1, await marks());
  for (let i = 0; i < 3; i++) await key("ArrowRight");
  await command("mark.hold.normal");
  check("calderón sobre un silencio", (await drawn("fermata")) === 1 && (await score()).parts[0].measures.some((m) => m.events.some((e) => e.kind === "rest" && e.fermata === "normal")), await marks());
});
