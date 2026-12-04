// Copy, cut, paste and repeat from the keyboard.
import { uiTest } from "./driver.js";

uiTest("copiar, cortar, pegar y repetir", async (app, check) => {
  const { ev, score, key } = app;
  const ctrl = (k) => key(k, { ctrlKey: true });
  const bar = async (m) => (await score()).parts[0].measures[m].events.map((e) => (e.kind === "note" ? "CDEFGAB"[e.pitches[0].step] : "-")).join("");
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const goto = async (m) => { await key("Home"); for (let i = 0; i < m; i++) await key("ArrowRight"); };
  await app.start();
  await key("v", { ctrlKey: true });
  check("sin nada copiado lo dice", (await status()).includes("portapapeles está vacío"), await status());
  // C D E F in the first measure
  await key("n"); for (const k of ["c", "d", "e", "f"]) await key(k); await key("Escape");
  await key("Home");
  await key("ArrowRight", { shiftKey: true });
  await ctrl("c");
  // measure 1: after the four quarters comes the whole rest of measure 2
  await goto(4);
  await ctrl("v");
  check("copiar y pegar dos notas", (await bar(1)) === "CD-" && (await bar(0)) === "CDEF", `${await bar(0)} ${await bar(1)}`);
  await key("r");
  check("R repite lo pegado justo detrás", (await bar(1)) === "CDCD", await bar(1));
  await key("r");
  check("R otra vez sigue en el compás siguiente", (await bar(2)).startsWith("CD"), await bar(2));
  await ctrl("z"); await ctrl("z"); await ctrl("z");
  check("deshacer cada pegado", (await bar(1)) === "-" && (await bar(2)) === "-", `${await bar(1)} ${await bar(2)}`);
  // whole measure: cut and paste further on
  await key("Home");
  await key("ArrowRight", { shiftKey: true }); await key("ArrowRight", { shiftKey: true }); await key("ArrowRight", { shiftKey: true });
  await ctrl("x");
  check("cortar deja silencios", (await bar(0)) === "-", await bar(0));
  await goto(2);
  await ctrl("v");
  check("y se pega donde está el cursor", (await bar(2)) === "CDEF", await bar(2));
  // in a text field the keys belong to the field
  const before = JSON.stringify(await score());
  await ev(`(() => { const i = document.querySelector(".topbar input.tempo"); i.focus(); for (const k of ["r", "v", "x"]) i.dispatchEvent(new KeyboardEvent("keydown", { key: k, ctrlKey: k !== "r", bubbles: true, cancelable: true })); i.blur(); })()`);
  await app.settle(200);
  check("en un campo de texto las teclas no tocan la partitura", JSON.stringify(await score()) === before);
});
