// Pictures, audio and printing, from the menu. The file dialogs of the system are answered by the test.
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { uiTest, sleep } from "./driver.js";

uiTest("exportar PNG, SVG y audio, e imprimir", async (app, check) => {
  const { ev, key } = app;
  const dir = mkdtempSync(path.join(tmpdir(), "nova-export-"));
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const until = async (what) => {
    for (let i = 0; i < 300 && !what.test(await status()); i++) await sleep(200);
    return status();
  };
  /** What the next dialogs answer. Their requests are answered before they reach the application, so that no window
   *  of the system opens: one left open would hang the test. */
  const answer = (save, replace = false) => ev(`(() => {
    window.__realFetch ??= window.fetch.bind(window);
    window.__asked = [];
    window.fetch = (input, init) => {
      const url = decodeURIComponent(String(input.url ?? input));
      const dialog = url.match(/plugin:dialog[|]([a-z]+)/);
      if (!dialog) return window.__realFetch(input, init);
      window.__asked.push(dialog[1]);
      const reply = dialog[1] === "save" ? ${JSON.stringify(save)} : ${JSON.stringify(replace)} ? "Yes" : "No";
      return Promise.resolve(new Response(JSON.stringify(reply), { headers: { "Tauri-Response": "ok", "content-type": "application/json" } }));
    };
    return true;
  })()`);
  /** Nothing is asked for real unless the replacement works: an unanswered dialog stays on the user's screen. */
  const probe = async () => {
    await answer("prueba");
    return ev(`window.__TAURI_INTERNALS__.invoke("plugin:dialog|save", { options: {} })`);
  };
  const menu = async (sub, id) => {
    await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Archivo").click()`); await sleep(150);
    if (sub) { await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === ${JSON.stringify(sub)}).click()`); await sleep(150); }
    await app.click(`.menu-popup [data-command="${id}"]`);
  };

  await app.start();
  await key("n"); await key("4"); await key("c"); await key("e"); await key("g"); await key("Escape");
  const one = path.join(dir, "obra.png");
  const works = (await probe()) === "prueba";
  check("se pueden contestar los diálogos", works);
  if (!works) return;
  await answer(one);
  await menu("Exportar", "file.export.png");
  await until(/Exportad|No se/);
  const png = existsSync(one) ? readFileSync(one) : Buffer.alloc(24);
  check("el PNG es de una hoja A4 a 300 ppp", png.readUInt32BE(16) === 2480 && png.readUInt32BE(20) === 3508, [png.readUInt32BE(16), png.readUInt32BE(20), await status()]);

  const drawing = path.join(dir, "obra.svg");
  await answer(drawing);
  await menu("Exportar", "file.export.svg");
  await until(/Exportad.*svg|No se/);
  const svg = existsSync(drawing) ? readFileSync(drawing, "utf8") : "";
  check("el SVG mide un A4", svg.includes('width="210mm" height="297mm"'), svg.slice(0, 200));
  check("y no necesita fuentes", svg.includes("<path") && !svg.includes("<text"));

  // enough measures for two pages
  await app.invoke("add_measures", { count: 120 });
  await app.reload();
  writeFileSync(path.join(dir, "larga-1.png"), "de antes");
  const long = path.join(dir, "larga.png");
  await answer(long, false);
  await menu("Exportar", "file.export.png");
  await until(/No se exportó|Exportad/);
  check("si un archivo de página ya existe, pregunta", (await ev(`window.__asked.join()`)) === "save,message", await ev(`window.__asked.join()`));
  check("y si se dice que no, no escribe nada", readFileSync(path.join(dir, "larga-1.png"), "utf8") === "de antes" && !existsSync(path.join(dir, "larga-2.png")), await status());
  await answer(long, true);
  await menu("Exportar", "file.export.png");
  await until(/páginas|No se pudo/);
  check("si se dice que sí, escribe todas las páginas", readFileSync(path.join(dir, "larga-1.png")).length > 1000 && existsSync(path.join(dir, "larga-2.png")), await status());

  const sound = path.join(dir, "obra.wav");
  await answer(sound);
  await menu("Exportar", "file.export.wav");
  const said = await until(/Exportado: .*wav|No se pudo/);
  const wav = existsSync(sound) ? readFileSync(sound) : Buffer.alloc(44);
  const seconds = wav.length / (44100 * 4);
  check("el audio es un WAV estéreo de 44,1 kHz", wav.toString("ascii", 0, 4) === "RIFF" && wav.readUInt16LE(22) === 2 && wav.readUInt32LE(24) === 44100, said);
  // 136 measures of 4/4 at 100: some 5 minutes and a half
  check("dura lo que la pieza", seconds > 250 && seconds < 400, seconds);
  let peak = 0;
  for (let i = 1000; i + 1 < Math.min(wav.length, 44100 * 4); i += 2) peak = Math.max(peak, Math.abs(wav.readInt16LE(i)));
  check("y se oye al principio", peak > 10000, peak);

  // printing: the print dialog is not opened; the sheets it would print are checked
  await ev(`window.print = () => { window.__printed = (window.__printed ?? 0) + 1; }`);
  await key("p", { ctrlKey: true });
  await sleep(500);
  check("Ctrl+P manda a imprimir", (await ev(`window.__printed`)) === 1);
  const sheets = await ev(`document.querySelectorAll("#print-root > svg").length`);
  check("con las páginas de la partitura", sheets >= 2, sheets);
  check("que no se ven en pantalla", await ev(`getComputedStyle(document.getElementById("print-root")).display === "none"`));
  const pdf = await app.send("Page.printToPDF", { preferCSSPageSize: true, printBackground: true });
  const text = Buffer.from(pdf.result.data, "base64").toString("latin1");
  const pages = (text.match(/\/Type\s*\/Page\b/g) ?? []).length;
  check("salen tantas hojas como páginas", pages === sheets, [pages, sheets]);
  const box = text.match(/\/MediaBox\s*\[\s*0\s+0\s+([\d.]+)\s+([\d.]+)/);
  check("del tamaño A4", !!box && Math.abs(box[1] - 595) < 3 && Math.abs(box[2] - 842) < 3, box?.slice(1));
  writeFileSync("C:/Users/ta_jo/AppData/Local/Temp/claude/s/811330564096/scratchpad/print.pdf", Buffer.from(pdf.result.data, "base64"));
});
