// Ensembles from a template, families of instruments (bracket, barlines) and reordering.
import { uiTest } from "./driver.js";

uiTest("plantillas, corchetes y orden de instrumentos", async (app, check) => {
  const { ev, score, click, settle } = app;
  await app.start();
  const names = async () => (await score()).parts.map((p) => p.name).join("|");
  const families = async () => (await score()).parts.map((p) => (p.group ? p.group.kind[0].toUpperCase() : p.in_group ? "+" : ".")).join("");
  const count = (selector) => ev(`document.querySelectorAll("svg.score ${selector}").length`);
  /** Do something to the card of the instrument in position `i`. */
  const card = async (i, code) => {
    await ev(`(() => { const c = document.querySelectorAll(".instruments .inst")[${i}]; ${code} })()`);
    await settle(150);
  };

  // a new score from a template, through the dialog
  await app.key("n", { ctrlKey: true });
  await settle(200);
  await ev(`(() => { const s = document.querySelector('.dialog select[name="template"]'); s.value = [...s.options].find((o) => o.textContent === "Cuarteto de cuerda").value; s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await click('.dialog button[type="submit"]');
  await settle(300);
  check("cuarteto de cuerda", (await names()) === "Violín I|Violín II|Viola|Violonchelo", await names());
  check("en una familia con barras unidas", (await families()) === "B+++" && (await score()).parts[0].group.barlines === true, await families());
  check("se dibuja el corchete y la línea del sistema", (await count(".group.bracket")) >= 1 && (await count(".system-line")) >= 1);

  await click('[data-tab="instruments"]');
  await card(3, `c.querySelector('[data-family="leave"]').click()`);
  check("sacar del grupo", (await families()) === "B++.", await families());
  await card(3, `c.querySelector('[data-family="join"]').click()`);
  check("agrupar con el de arriba", (await families()) === "B+++", await families());
  await card(0, `const s = c.querySelector('[data-family="kind"]'); s.value = "square"; s.dispatchEvent(new Event("change", { bubbles: true }));`);
  check("otro tipo de corchete", (await families()) === "S+++" && (await count(".group.square")) >= 1, await families());
  await card(0, `c.querySelector('[data-family="barlines"]').click()`);
  check("sin barras unidas", !(await score()).parts[0].group.barlines);

  await card(3, `c.querySelector('[data-move="up"]').click()`);
  check("subir un instrumento", (await names()) === "Violín I|Violín II|Violonchelo|Viola", await names());
  check("la familia sigue en su sitio", (await families()) === "S+++", await families());
  await card(0, `c.querySelector('[data-move="down"]').click()`);
  check("bajar un instrumento", (await names()) === "Violín II|Violín I|Violonchelo|Viola", await names());
  await app.command("edit.undo");
  check("deshacer", (await names()) === "Violín I|Violín II|Violonchelo|Viola", await names());
  await card(0, `c.querySelector('[data-family="leave"]').click()`);
  check("deshacer el grupo", (await families()) === "....", await families());

  // an ensemble with a two-staff instrument and several families
  await app.invoke("new_score", { title: "x", num: 4, den: 4, fifths: 0, measures: 4, parts: [{ name: "Flauta", staves: ["treble"], program: 73 }, { name: "Piano", staves: ["treble", "bass"], program: 0 }], groups: [] });
  await app.reload();
  check("llave del piano", (await count(".brace")) >= 1 && (await names()) === "Flauta|Piano|Piano", await names());
});
