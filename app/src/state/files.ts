/** Files: new, open, save, import, export, and the protection of unsaved work. */
import type { starterOf } from "../instruments";
import { createEffect, createSignal, onCleanup } from "solid-js";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { api, AudioOptions } from "../api";
import { scoreToSvgPages } from "../pdfExport";
import { printPages } from "../print";
import { instruments, partName, partView, type Score } from "../types";
import { AUDIO_EXTENSIONS, fileKind, openFilters, PRINT_EXTENSIONS } from "../fileTypes";
import type { Editor } from "./editor";

/** Resolution of the exported PNG, enough to print. */
const PNG_DPI = 300;

export function createFiles(ed: Editor) {
  const { score, cursor, setStatus, run, apply, dirty, setDirty, goToStart } = ed;
  const [showNew, setShowNew] = createSignal(false);
  const [audioFile, setAudioFile] = createSignal<string | null>(null);
  /** Reconocimiento óptico (Audiveris): diálogo de instalación y reconocimiento en curso. */
  const [omrSetup, setOmrSetup] = createSignal(false);
  const [omrBusy, setOmrBusy] = createSignal<string | null>(null);

  // ---- cambios sin guardar y copia de recuperación --------------------
  /** Acción que descartaría los cambios, a la espera de que el usuario decida. */
  const [unsaved, setUnsaved] = createSignal<{ run: () => unknown } | null>(null);
  /** Copia de una sesión que se cerró sin guardar. */
  const [recovery, setRecovery] = createSignal<{ title: string; age_secs: number } | null>(null);
  /** No se escribe ninguna copia hasta haber mirado si quedaba una anterior. */
  let recoveryChecked = false;
  let autosavePending = false;
  createEffect(() => {
    score();
    autosavePending = true;
  });
  const autosaveTimer = setInterval(() => {
    if (!recoveryChecked || !autosavePending || !dirty()) return;
    autosavePending = false;
    api.autosave().catch((e) => {
      autosavePending = true;
      setStatus(`No se pudo guardar la copia de recuperación: ${e}`);
    });
  }, 10000);
  onCleanup(() => clearInterval(autosaveTimer));

  /** Ejecuta `action` ya, o pregunta antes si hay cambios sin guardar. */
  const guard = (action: () => unknown) => {
    if (dirty()) setUnsaved({ run: action });
    else void action();
  };
  /** La partitura en pantalla ya está a salvo (guardada, abierta o nueva). */
  const markClean = () => {
    setDirty(false);
    void api.discardRecovery().catch(() => {});
  };
  const recover = async () => {
    setRecovery(null);
    goToStart();
    if (await run(api.recoverScore(), false)) {
      nowhere();
      setDirty(true);
      setStatus("Trabajo recuperado. Guárdalo para conservarlo.");
    }
    recoveryChecked = true;
  };
  const dropRecovery = async () => {
    setRecovery(null);
    await api.discardRecovery().catch((e) => setStatus(String(e)));
    recoveryChecked = true;
  };

  // ---- new / open / save -----------------------------------------------------
  const create = async (title: string, composer: string, num: number, den: number, fifths: number, measures: number, ensemble?: ReturnType<typeof starterOf>) => {
    setShowNew(false);
    goToStart();
    if (await run(api.newScore(title, composer, num, den, fifths, measures, ensemble), false)) {
      nowhere();
      markClean();
      ed.setLastMidi(67);
    }
  };
  /** The title as a file name: without the characters Windows refuses, and never empty. */
  const safe = (t: string) => t.replace(/[\\/:*?"<>|]/g, "_").trim() || "Sin título";
  const fileName = (ext: string) => `${safe(score()!.title)}.${ext}`;
  // ---- where the score lives ---------------------------------------------------
  /** `file`: the .nova Ctrl+S writes to. `source`: another format it was opened from, only to suggest a name. */
  const [origin, setOrigin] = createSignal<{ file: string | null; source: string | null }>({ file: null, source: null });
  const nowhere = () => setOrigin({ file: null, source: null });
  /** Only a .nova keeps everything, so no other format is ever written over by saving. */
  const cameFrom = (path: string) =>
    setOrigin(/\.nova$/i.test(path) ? { file: path, source: null } : { file: null, source: path });

  // ---- recent files ------------------------------------------------------------
  const [recent, setRecent] = createSignal<string[]>([]);
  const remember = (path: string) =>
    api.addRecent(path).then(setRecent).catch((e) => setStatus(`No se pudo anotar el archivo reciente: ${e}`));
  const clearRecent = async () => {
    await api.clearRecent().catch((e) => setStatus(String(e)));
    setRecent([]);
  };
  /** `false` si el usuario canceló o no se pudo escribir. */
  const writeTo = async (path: string) => {
    try {
      await api.save(path);
      setOrigin({ file: path, source: null });
      markClean();
      void remember(path);
      setStatus(`Guardado: ${path}`);
      return true;
    } catch (e) {
      setStatus(String(e));
      return false;
    }
  };
  /** «Guardar como»: always asks. */
  const saveAs = async () => {
    const { file, source } = origin();
    const suggested = file ?? source?.replace(/\.[^.\\/]*$/, ".nova") ?? fileName("nova");
    const path = await save({ filters: [{ name: "NovaScore", extensions: ["nova"] }], defaultPath: suggested });
    return path ? writeTo(path) : false;
  };
  /** Ctrl+S: straight to the file of the score; asks only when it has none yet. */
  const doSave = async () => {
    const { file } = origin();
    return file ? writeTo(file) : saveAs();
  };
  /** Open whatever the file is: a score, audio to transcribe or a printed score to recognise. */
  const openPath = async (path: string) => {
    const kind = fileKind(path);
    if (kind === "audio") {
      setAudioFile(path);
      return;
    }
    if (kind === "print") {
      if ((await api.omrStatus()).found) await recognize(path);
      else setOmrSetup(true);
      return;
    }
    try {
      const r = await api.open(path);
      cameFrom(path);
      goToStart();
      apply(r.score, false);
      // a MIDI file is a performance turned into a score: it only exists here until it is saved
      if (kind === "midi") setDirty(true);
      else markClean();
      setStatus(r.warnings.length ? `Abierto. ${r.warnings.join(" ")}` : `Abierto: ${path}`);
      await remember(path);
    } catch (e) {
      setStatus(String(e));
    }
  };
  const doOpen = async () => {
    const path = await open({ filters: openFilters(), multiple: false });
    if (typeof path === "string") await openPath(path);
  };
  const resolveUnsaved = async (choice: "save" | "discard" | "cancel") => {
    const pending = unsaved();
    setUnsaved(null);
    if (!pending || choice === "cancel") return;
    if (choice === "save" && !(await doSave())) return;
    await pending.run();
  };

  // ---- export ------------------------------------------------------------------
  const exportMuseScore = async () => {
    const path = await save({ filters: [{ name: "MuseScore", extensions: ["mscz", "mscx"] }], defaultPath: fileName("mscz") });
    if (!path) return;
    try {
      await api.exportMscz(path);
      setStatus(`Guardado como MuseScore: ${path}`);
    } catch (e) {
      setStatus(`No se pudo guardar como MuseScore: ${e}`);
    }
  };
  const exportAs = async (kind: "midi" | "xml") => {
    const ext = kind === "midi" ? "mid" : "musicxml";
    const path = await save({ filters: [{ name: kind === "midi" ? "MIDI" : "MusicXML", extensions: [ext] }], defaultPath: fileName(ext) });
    if (!path) return;
    try {
      await (kind === "midi" ? api.exportMidi(path) : api.exportMusicxml(path));
      setStatus(`Exportado: ${path}`);
    } catch (e) {
      setStatus(String(e));
    }
  };
  const exportPdf = async () => {
    const path = await save({ filters: [{ name: "PDF", extensions: ["pdf"] }], defaultPath: fileName("pdf") });
    if (!path) return;
    try {
      setStatus("Generando PDF…");
      await api.exportPdf(path, scoreToSvgPages(score()!));
      setStatus(`Exportado: ${path}`);
    } catch (e) {
      setStatus(`No se pudo exportar el PDF: ${e}`);
    }
  };
  /** One picture per page; several pages are numbered, and files in the way are only replaced if the user says so. */
  const writeImages = async (path: string, svgs: string[]) => {
    const taken = await api.exportImages(path, svgs, PNG_DPI, false);
    if (taken.length) {
      const replace = await ask(`Ya existen ${taken.length} de los archivos de las páginas, como «${taken[0]}». ¿Reemplazarlos?`, { title: "NovaScore", kind: "warning" });
      if (!replace) return setStatus("No se exportó nada.");
      await api.exportImages(path, svgs, PNG_DPI, true);
    }
    setStatus(svgs.length > 1 ? `Exportadas ${svgs.length} páginas, numeradas, junto a ${path}` : `Exportado: ${path}`);
  };
  const exportImages = async (kind: "png" | "svg") => {
    const name = kind.toUpperCase();
    const path = await save({ filters: [{ name, extensions: [kind] }], defaultPath: fileName(kind) });
    if (!path) return;
    try {
      setStatus(`Generando ${name}…`);
      await writeImages(path, scoreToSvgPages(score()!));
    } catch (e) {
      setStatus(`No se pudo exportar el ${name}: ${e}`);
    }
  };
  /** What is on screen goes to the printer: the full score, or the part being viewed. */
  const print = () => {
    const s = score()!;
    const only = ed.viewStaves();
    try {
      const view = only ? partView(s, only) : s;
      printPages(only ? partPages(s, only[0]) : scoreToSvgPages(s), view.page);
    } catch (e) {
      setStatus(`No se pudo imprimir: ${e}`);
    }
  };
  const partOf = (s: Score, part: number) => partName(s, instruments(s).find((r) => r.includes(part))!);
  const partPages = (s: Score, part: number) => {
    const only = instruments(s).find((r) => r.includes(part))!;
    return scoreToSvgPages(partView(s, only), { only, multiRests: !s.parts[only[0]].excerpt?.no_multi_rests });
  };
  /** Parts for the players: one PDF with the part under the cursor, or one PDF per part in a folder. Runs of rests are grouped. */
  const exportParts = async (kind: "one" | "all") => {
    const s = score()!;
    try {
      if (kind === "one") {
        const i = cursor().part;
        const path = await save({ filters: [{ name: "PDF", extensions: ["pdf"] }], defaultPath: `${safe(`${s.title} - ${partOf(s, i)}`)}.pdf` });
        if (!path) return;
        setStatus("Generando la parte…");
        await api.exportPdf(path, partPages(s, i));
        setStatus(`Parte «${partOf(s, i)}» exportada: ${path}`);
      } else {
        const dir = await open({ directory: true, title: "Carpeta para los PDF de las partes" });
        if (!dir || Array.isArray(dir)) return;
        setStatus("Generando las partes…");
        const heads = instruments(s).map((r) => r[0]);
        for (const [k, i] of heads.entries()) {
          const name = partOf(s, i);
          // two instruments with the same name must not overwrite each other
          const dup = heads.filter((h) => partOf(s, h) === name).length > 1 ? ` (${k + 1})` : "";
          await api.exportPdf(`${dir}/${safe(s.title)} - ${safe(name)}${dup}.pdf`, partPages(s, i));
        }
        setStatus(`${heads.length} partes exportadas en ${dir}`);
      }
    } catch (e) {
      setStatus(`No se pudo exportar las partes: ${e}`);
    }
  };

  // ---- import ------------------------------------------------------------------
  /** Show an imported score as unsaved work. */
  const showImported = (s: Parameters<typeof apply>[0], message: string, source: string | null = null) => {
    setOrigin({ file: null, source });
    goToStart();
    apply(s, false);
    setDirty(true);
    setStatus(message);
  };
  const importFile = async (kind: "xml" | "midi" | "mscz") => {
    const filters = {
      xml: [{ name: "MusicXML", extensions: ["musicxml", "xml", "mxl"] }],
      midi: [{ name: "MIDI", extensions: ["mid", "midi"] }],
      mscz: [{ name: "MuseScore", extensions: ["mscz", "mscx"] }],
    }[kind];
    const path = await open({ filters, multiple: false });
    if (typeof path !== "string") return;
    try {
      setStatus("Importando…");
      const r = await (kind === "xml" ? api.importMusicxml(path) : kind === "midi" ? api.importMidi(path) : api.importMscz(path));
      showImported(r.score, r.warnings.length ? `Importado. ${r.warnings.join(" ")}` : `Importado: ${path}`, path);
      void remember(path);
    } catch (e) {
      setStatus(String(e));
    }
  };
  const startOmr = async () => {
    const st = await api.omrStatus();
    if (!st.found) {
      setOmrSetup(true);
      return;
    }
    const path = await open({ filters: [{ name: "Partitura impresa (PDF o imagen)", extensions: PRINT_EXTENSIONS }], multiple: false });
    if (typeof path === "string") await recognize(path);
  };
  const recognize = async (path: string) => {
    const name = path.split(/[\/]/).pop() ?? path;
    setOmrBusy(name);
    setStatus("Reconociendo la partitura con Audiveris… (puede tardar varios minutos)");
    try {
      const r = await api.importOmr(path);
      showImported(r.score, r.warnings.join(" "));
    } catch (e) {
      setStatus(`No se pudo reconocer la partitura: ${e}`);
    } finally {
      setOmrBusy(null);
    }
  };
  const chooseAudiveris = async () => {
    // on Windows only programs can be picked, so the score cannot be chosen here by mistake
    const filters = navigator.userAgent.includes("Windows") ? [{ name: "Programa Audiveris (Audiveris.exe)", extensions: ["exe", "bat", "cmd"] }] : undefined;
    const path = await open({ multiple: false, title: "Programa Audiveris (no la partitura)", filters });
    if (typeof path !== "string") return;
    try {
      const st = await api.setOmrPath(path);
      if (st.found) {
        setOmrSetup(false);
        setStatus(`Audiveris configurado: ${st.path}. Pulsa de nuevo «Importar partitura impresa».`);
      }
    } catch (e) {
      setStatus(String(e));
    }
  };
  const pickAudio = async () => {
    const path = await open({ filters: [{ name: "Audio", extensions: AUDIO_EXTENSIONS }], multiple: false });
    if (typeof path === "string") setAudioFile(path);
  };
  const importAudio = async (path: string, options: AudioOptions) => {
    setAudioFile(null);
    try {
      setStatus("Transcribiendo audio… (puede tardar un poco)");
      const r = await api.importAudio(path, options);
      showImported(r.score, r.warnings.join(" "));
    } catch (e) {
      setStatus(`No se pudo transcribir el audio: ${e}`);
    }
  };

  // ---- startup / closing -----------------------------------------------------
  /** Ask before closing the window with unsaved work. */
  const watchClose = () =>
    getCurrentWindow().onCloseRequested((event) => {
      if (!dirty()) return;
      event.preventDefault();
      setUnsaved({
        run: async () => {
          await api.discardRecovery().catch(() => {});
          await getCurrentWindow().destroy();
        },
      });
    });

  /** What the app was launched to do: recognise a printed score, export a PDF and quit, or offer the recovery copy. */
  const startup = async () => {
    setRecent(await api.recentFiles().catch(() => []));
    const given = await api.startupFile().catch(() => null);
    if (given) cameFrom(given);
    // `novascore.exe partitura.pdf`: the recognition runs while the window opens; wait for it before anything else
    let omr = await api.omrStartup();
    if (omr.state === "running") {
      setOmrBusy(omr.name ?? "partitura");
      setStatus("Reconociendo la partitura con Audiveris… (puede tardar varios minutos)");
      await new Promise<void>(async (resolve) => {
        const un = await listen("omr-finished", () => {
          un();
          resolve();
        });
        const again = await api.omrStartup(); // it may have finished before we started listening
        if (again.state === "done") {
          un();
          omr = again;
          resolve();
        }
      });
      if (omr.state === "running") omr = await api.omrStartup();
      setOmrBusy(null);
    }
    if (omr.state === "done") {
      if (omr.imported) showImported(omr.imported.score, omr.imported.warnings.join(" "));
      else setStatus(`No se pudo reconocer la partitura: ${omr.error}`);
    }
    // Headless-style export: NOVASCORE_EXPORT_PDF=out.pdf novascore score.musicxml
    const out = await api.startupExport();
    if (out) {
      try {
        await new Promise((r) => setTimeout(r, 400)); // let the music font load
        await document.fonts.load("40px Bravura");
        const part = await api.startupExportPart();
        const s = score()!;
        const pages = part != null && part < s.parts.length ? partPages(s, part) : scoreToSvgPages(s);
        // the same, to pictures, when the name says so
        if (/\.(png|svg)$/i.test(out)) await api.exportImages(out, pages, PNG_DPI, true);
        else await api.exportPdf(out, pages);
      } finally {
        await api.quit();
      }
      return;
    }
    const left = await api.recoveryInfo();
    if (left) setRecovery(left);
    else recoveryChecked = true;
  };

  /** A dialog of this module is open: the keyboard shortcuts stay off. */
  const modalOpen = () => !!(showNew() || audioFile() || omrSetup() || omrBusy() || unsaved() || recovery());

  return {
    showNew, setShowNew, audioFile, setAudioFile, omrSetup, setOmrSetup, omrBusy, unsaved, recovery, modalOpen,
    guard, resolveUnsaved, recover, dropRecovery, create, save: doSave, saveAs, file: () => origin().file, open: doOpen, openPath, recent, clearRecent,
    exportMuseScore, exportAs, exportPdf, exportImages, print, exportParts, importFile, startOmr, chooseAudiveris, pickAudio, importAudio,
    watchClose, startup,
  };
}

export type Files = ReturnType<typeof createFiles>;
