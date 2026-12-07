// Preferences: theme and shortcuts that are changed, used, saved and restored.
import { uiTest, sleep } from "./driver.js";

uiTest("preferencias", async (app, check) => {
  const { ev, key } = app;
  await app.start();
  await key(",", { ctrlKey: true });
  await sleep(300);
  check("Ctrl+, abre las preferencias", await ev(`!!document.querySelector(".dialog.prefs")`));
  await ev(`(() => { const s = document.querySelector(".dialog.prefs select"); s.value = "light"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await sleep(200);
  check("el tema claro se aplica", (await ev(`document.documentElement.dataset.theme`)) === "light");
  // give «Ligadura» (tie) the key J: click its shortcut, press the keys
  const id = await ev(`(() => { const r = document.querySelector('.dialog.prefs tr[data-command="mark.slur"]'); return r ? "ok" : "no"; })()`);
  check("la lista trae las órdenes", id === "ok", id);
  await ev(`document.querySelector('.dialog.prefs tr[data-command="mark.slur"] .keybtn').click()`);
  await sleep(200);
  await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "q", ctrlKey: true, altKey: true, bubbles: true, cancelable: true }))`);
  await sleep(200);
  const saved = await ev(`localStorage.getItem("novascore.keys")`);
  check("el cambio se guarda", !!saved && JSON.parse(saved)["mark.slur"]?.[0] === "Ctrl+Alt+Q", saved);
  await ev(`document.querySelector('.dialog.prefs tr[data-command="mark.slur"] .keybtn[title^="Volver"]').click()`);
  await sleep(200);
  check("se puede volver al de fábrica", (await ev(`localStorage.getItem("novascore.keys")`)) === "{}");
  await key("Escape");
  await sleep(200);
  check("Esc cierra", !(await ev(`!!document.querySelector(".dialog.prefs")`)));
  await ev(`localStorage.removeItem("novascore.theme"); localStorage.removeItem("novascore.keys")`);
});
