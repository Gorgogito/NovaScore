// Palettes: favourites with the right click, workspaces and hiding palettes.
import { uiTest, sleep } from "./driver.js";

uiTest("paletas personalizables", async (app, check) => {
  const { ev } = app;
  await app.start();
  await ev(`localStorage.removeItem("novascore.palettes.layout")`);
  await app.reload();
  const heads = () => ev(`[...document.querySelectorAll(".palette-head")].map((h) => h.textContent.replace(/[▾▸]/g, "").trim())`);
  const all = await heads();
  check("«Mis favoritos» es la primera paleta", all[0] === "Mis favoritos", all.slice(0, 3));
  await ev(`(() => { const s = document.querySelector('select[aria-label="Espacio de trabajo"]'); s.value = "Básico"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await sleep(300);
  const basic = await heads();
  check("el espacio Básico muestra menos paletas", basic.length < all.length && !basic.includes("Plicas y vigas"), basic.length + " de " + all.length);
  // open Dinámicas, right click on a symbol
  await ev(`[...document.querySelectorAll(".palette-head")].find((h) => h.textContent.includes("Dinámicas")).click()`);
  await sleep(200);
  await ev(`document.querySelector('.palette-cells [data-command^="mark.dynamic."]').dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))`);
  await sleep(300);
  const saved = JSON.parse(await ev(`localStorage.getItem("novascore.palettes.layout")`));
  check("el clic derecho lo añade a favoritos", saved.favorites.length === 1 && saved.favorites[0].startsWith("mark.dynamic."), saved);
  await ev(`[...document.querySelectorAll(".palette-head")].find((h) => h.textContent.includes("Mis favoritos")).click()`);
  await sleep(200);
  check("aparece en «Mis favoritos»", await ev(`!!document.querySelector('.palette-group:first-of-type .palette-cells [data-command="${saved.favorites[0]}"]')`));
  await ev(`[...document.querySelectorAll(".palette-tools button")].find((b) => b.textContent === "Personalizar").click()`);
  await sleep(200);
  await ev(`document.querySelectorAll(".palette-custom-row input[type=checkbox]")[1].click()`);
  await sleep(200);
  const ws = await ev(`document.querySelector('select[aria-label="Espacio de trabajo"]').value`);
  check("al cambiar a mano pasa a «Personalizado»", ws === "Personalizado", ws);
  await ev(`localStorage.removeItem("novascore.palettes.layout")`);
});
