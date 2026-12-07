// Percussion: the drum palette writes each instrument on its line and with its own notehead.
import { uiTest, sleep } from "./driver.js";

uiTest("batería: paleta, líneas y cabezas", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  await app.invoke("add_part", { name: "Batería", staves: ["treble"], program: 0, percussion: true, transpose: null, tuning: null });
  await app.invoke("remove_part", { part: 0 });
  await app.reload();
  const palette = () => ev(`[...document.querySelectorAll(".palette-head")].map((b) => b.textContent)`);
  check("la paleta «Batería» aparece con un pentagrama de percusión", (await palette()).some((t) => t.includes("Batería")), await palette());
  await ev(`(() => { const i = document.querySelector(".palettes .search"); i.value = "hi-hat"; i.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await sleep(200);
  const cells = () => ev(`[...document.querySelectorAll(".palette-cells .cell")].map((c) => c.dataset.command)`);
  check("la búsqueda encuentra los hi-hat", (await cells()).join() === "drum.42,drum.46,drum.44", await cells());
  const click = async (id) => { await ev(`document.querySelector('[data-command="${id}"]').click()`); await sleep(300); };
  await key("n");
  await click("drum.42");
  const pitches = async () => {
    const s = await app.score();
    return JSON.stringify(s).match(/"pitches":\[\{[^\]]*\}\]/g) ?? [];
  };
  check("el hi-hat se escribió", (await pitches()).length >= 1 && (await pitches())[0].includes("\"octave\""), await pitches());
  const glyphs = async () => ev(`[...document.querySelectorAll("svg.score text[font-family='Bravura']")].map((t) => t.textContent.codePointAt(0).toString(16))`);
  check("se dibuja con cabeza de cruz (e0a9)", (await glyphs()).includes("e0a9"), await glyphs());
});
