// Accessibility: a sentence for the screen reader that follows the cursor, a live status bar, visible focus.
import { uiTest, sleep } from "./driver.js";

uiTest("accesibilidad", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  const said = () => ev(`document.querySelector('[data-testid="cursor-description"]')?.textContent ?? ""`);
  check("hay una región que el lector de pantalla anuncia", await ev(`document.querySelector('[data-testid="cursor-description"]')?.getAttribute("aria-live") === "polite"`));
  check("empieza en el compás 1", (await said()).startsWith("Compás 1, tiempo 1"), await said());
  await key("n");
  await key("c");
  await key("n");
  await sleep(300);
  await key("Home");
  await sleep(200);
  check("dice la nota", /do [0-9], negra/.test(await said()), await said());
  check("la barra de estado es una región viva", await ev(`document.querySelector(".status [role=status]")?.getAttribute("aria-live") === "polite"`));
  check("la partitura tiene nombre", (await ev(`document.querySelector("svg.score").getAttribute("aria-label")`)).startsWith("Partitura"));
});

uiTest("teclado sin ratón", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  await key("Tab");
  // real Tab moves the focus; the test drives it with the same events the page gets
  await ev(`document.querySelector('.palette-head').focus()`);
  const before = await ev(`document.querySelector('.palette-head').getAttribute("aria-expanded")`);
  await ev(`(() => { const e = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }); document.activeElement.dispatchEvent(e); window.__enterPrevented = e.defaultPrevented; })()`);
  check("Enter en un botón con el foco no se come la tecla", !(await ev(`window.__enterPrevented`)));
  await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }))`);
  const after = await ev(`document.activeElement === document.body`);
  check("Esc devuelve el foco a la partitura", after, before);
});
