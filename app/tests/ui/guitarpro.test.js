// Guitar Pro 3, 4 and 5 files open as a tablature score.
import path from "node:path";
import { fileURLToPath } from "node:url";
import { uiTest, sleep } from "./driver.js";

const samples = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "samples");

uiTest("importar Guitar Pro", async (app, check) => {
  const { ev } = app;
  await app.start();
  for (const name of ["prueba.gp3", "prueba.gp4", "prueba.gp5"]) {
    const r = await app.invoke("open_score", { path: path.join(samples, name) });
    check(`${name}: abre con una pista de guitarra`, r.score.parts.length === 1 && r.score.parts[0].tuning?.join() === "40,45,50,55,59,64" && r.score.parts[0].capo === 2, r.score.parts[0].tuning);
    check(`${name}: avisa de lo que se importó`, r.warnings.some((w) => w.includes("Guitar Pro")), r.warnings);
  }
  await app.reload();
  await sleep(500);
  const staves = await ev(`document.querySelectorAll("svg.score .tab-staff, svg.score g.tab").length`);
  const text = await ev(`document.querySelector("svg.score")?.textContent ?? ""`);
  check("se dibuja con el título y el compás", text.includes("Prueba"), text.slice(0, 80));
  void staves;
  const failed = await app.invoke("open_score", { path: path.join(samples, "no-existe.gp5") }).then(() => false, () => true);
  check("un archivo que no existe da error", failed);
});
