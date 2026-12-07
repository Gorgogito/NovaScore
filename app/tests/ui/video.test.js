// The piece as a video: recorded as it plays, written to a file the browser can open.
import { existsSync, mkdtempSync, readFileSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { uiTest, sleep } from "./driver.js";

uiTest("exportar vídeo", async (app, check) => {
  const { ev } = app;
  await app.start();
  const dir = mkdtempSync(path.join(tmpdir(), "nova-video-"));
  // a short piece: two notes
  await app.invoke("enter_note", { part: 0, voice: 0, measure: 0, start: 0, ticks: 480, step: 0, alter: 0, octave: 4 });
  await app.invoke("enter_note", { part: 0, voice: 0, measure: 0, start: 480, ticks: 480, step: 2, alter: 0, octave: 4 });
  await app.reload();
  const status = () => ev(`document.querySelector(".status .grow").textContent`);
  const format = await ev(`(() => { const t = ["video/mp4;codecs=avc1.42E01E,mp4a.40.2", "video/webm;codecs=vp9,opus", "video/webm"]; return t.find((m) => MediaRecorder.isTypeSupported(m)) ?? null; })()`);
  check("el sistema sabe grabar vídeo", !!format, format);
  const ext = format?.startsWith("video/mp4") ? "mp4" : "webm";
  const out = path.join(dir, `prueba.${ext}`);
  await ev(`(() => {
    window.__realFetch ??= window.fetch.bind(window);
    window.fetch = (input, init) => {
      const url = decodeURIComponent(String(input.url ?? input));
      if (!/plugin:dialog[|]save/.test(url)) return window.__realFetch(input, init);
      return Promise.resolve(new Response(JSON.stringify(${JSON.stringify(out)}), { headers: { "Tauri-Response": "ok", "content-type": "application/json" } }));
    };
  })()`);
  await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === "Archivo").click()`);
  await sleep(150);
  await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === "Exportar").click()`);
  await sleep(150);
  await app.click('.menu-popup [data-command="file.export.video"]');
  let last = "";
  for (let i = 0; i < 300 && !/^(Exportado|No se pudo|Se canceló)/.test(last); i++) {
    await sleep(200);
    last = await status();
  }
  check("termina diciendo dónde quedó", last.startsWith("Exportado"), last);
  check("el archivo existe y no está vacío", existsSync(out) && statSync(out).size > 2000, existsSync(out) && statSync(out).size);
  if (existsSync(out)) {
    const head = readFileSync(out).subarray(0, 12);
    check("tiene la cabecera de su formato", ext === "webm" ? head[0] === 0x1a && head[1] === 0x45 : head.subarray(4, 8).toString() === "ftyp", [...head]);
  }
});
