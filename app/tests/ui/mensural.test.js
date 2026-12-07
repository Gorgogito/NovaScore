// Mensural notation: a way of drawing one instrument; the music is the same.
import { uiTest, sleep } from "./driver.js";

uiTest("notación mensural", async (app, check) => {
  const { ev } = app;
  await app.start();
  const before = JSON.stringify((await app.score()).parts[0].measures);
  const heads = () => ev(`[...document.querySelectorAll("svg.score text")].map((t) => t.textContent).join("")`);
  check("al principio se dibuja con cabezas modernas", !(await heads()).includes("") && !(await heads()).includes(""));
  await app.invoke("update_part", { part: 0, update: { mensural: true } });
  await app.reload();
  await sleep(500);
  const s = await app.score();
  check("la parte queda marcada", s.parts[0].mensural === true);
  check("la música no cambia", JSON.stringify(s.parts[0].measures) === before);
  const after = await heads();
  check("la clave y la armadura se dibujan mensurales", after.includes(""), after.slice(0, 20));
  await app.invoke("update_part", { part: 0, update: { mensural: false } });
  await sleep(300);
  check("se puede quitar", !(await app.score()).parts[0].mensural);
});
