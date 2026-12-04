// Page setup, system and page breaks, and the page view.
import { uiTest } from "./driver.js";

uiTest("página, saltos y vista de página", async (app, check) => {
  const { ev, score, key } = app;
  const count = (selector) => ev(`document.querySelectorAll("svg.score ${selector}").length`);
  const viewBox = () => ev(`document.querySelector("svg.score").getAttribute("viewBox").split(" ").map(Number)`);
  /** How many measures the first system holds. */
  const inFirst = () => ev(`(() => { const ys = [...document.querySelectorAll("svg.score .measure-number")].map((t) => t.getAttribute("y")); return ys.filter((y) => y === ys[0]).length; })()`);
  const measures = async () => (await score()).parts[0].measures;
  const dialog = async (action) => {
    await ev(`(() => { const d = document.querySelector(".page-dialog"); const set = (name, v) => { const i = d.querySelector('[name="' + name + '"]'); i.value = v; i.dispatchEvent(new Event("change", { bubbles: true })); }; ${action} })()`);
    await app.settle();
  };
  await app.start();
  await app.openPalettes(["Saltos y página"]);

  check("una hoja en la vista de página", (await count(".sheet")) === 1);
  const first = await viewBox();
  check("la página de siempre", first[2] === 1000 && first[3] === 1414, first);
  const usual = await inFirst();
  check("varios compases en el primer sistema", usual > 1, usual);

  await key("Enter");
  check("Enter pone un salto de sistema", (await measures())[0].layout_break === "system" && (await inFirst()) === 1);
  check("con su señal en pantalla", (await count(".layout-break")) === 1);
  await key("Enter");
  check("y lo quita", !(await measures())[0].layout_break && (await inFirst()) === usual);

  await key("Enter", { ctrlKey: true });
  check("Ctrl+Enter parte la página", (await measures())[0].layout_break === "page" && (await count(".sheet")) === 2, await count(".sheet"));
  check("las hojas, una bajo otra", (await viewBox())[3] === 1414 * 2 + 30, await viewBox());

  await app.palette("file.page");
  check("diálogo con los valores actuales", (await ev(`document.querySelector('.page-dialog [name="width"]').value`)) === "210");
  await dialog(`set("orientation", "h");`);
  await dialog(`d.querySelector('button[type="submit"]').click();`);
  const turned = (await score()).page;
  check("apaisada", turned.width === 29700 && turned.height === 21000, turned);
  check("y así se dibuja", (await viewBox())[2] === 1414, await viewBox());

  await app.palette("file.page");
  await dialog(`set("left", 100); set("right", 100);`);
  check("márgenes imposibles no se aplican", await ev(`document.querySelector('.page-dialog button[type="submit"]').disabled`) === false);
  await dialog(`set("left", 150); set("right", 150);`);
  check("y se explica", (await ev(`document.querySelector(".page-dialog .hint").textContent`)).includes("no dejan sitio") && (await ev(`document.querySelector('.page-dialog button[type="submit"]').disabled`)));
  await dialog(`d.querySelector('button[name="reset"]').click();`);
  check("volver a la predeterminada", !(await score()).page && (await viewBox())[2] === 1000);

  await key("z", { ctrlKey: true });
  check("deshacer en un paso", (await score()).page?.width === 29700);
});
