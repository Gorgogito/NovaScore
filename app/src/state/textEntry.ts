/** Editors of written text: lyrics (L), staff text (Ctrl+T) and chord symbols (K). */
import { nextRehearsal, type TextKind } from "../types";
import { createSignal } from "solid-js";
import { api } from "../api";
import { chordName, keyAt, transposeAt, voiceEvents } from "../types";
import type { Editor } from "./editor";

export function createTextEntry(ed: Editor) {
  const { score, viewed, viewStaves, cursor, setCursor, setStatus, run } = ed;

  // ---- chord symbols --------------------------------------------------------
  /** Editor del símbolo de acorde (clic en un acorde, o K en la posición del cursor). */
  const [chordEdit, setChordEdit] = createSignal<{ measure: number; tick: number; text: string; x: number; y: number } | null>(null);
  const openChordEditor = (measure: number, tick: number, x = 260, y = 230) => {
    const cur = score()?.chords?.find((c) => c.measure === measure && c.tick === tick);
    setChordEdit({ measure, tick, text: cur ? chordName(cur, keyAt(score()!, measure), transposeAt(viewed()!, viewed()!.parts[viewStaves()?.[0] ?? 0] ?? {}, measure)) : "", x, y });
  };
  const commitChord = async (text: string) => {
    const e = chordEdit();
    if (!e) return;
    if (await run(api.setChord(e.measure, e.tick, text, viewStaves()?.[0] ?? null))) {
      setChordEdit(null);
      setStatus(text.trim() ? `Acorde fijado en el compás ${e.measure + 1}.` : `Acorde del compás ${e.measure + 1} borrado.`);
    }
  };

  // ---- chord diagrams ----------------------------------------------------------
  const [diagramEdit, setDiagramEdit] = createSignal<{ measure: number; tick: number; text: string; x: number; y: number } | null>(null);
  const diagramText = (frets: number[]) => (frets.some((f) => f > 9) ? frets.map((f) => (f < 0 ? "x" : f)).join(",") : frets.map((f) => (f < 0 ? "x" : f)).join(""));
  const openDiagramEditor = (measure: number, tick: number, x = 260, y = 230) => {
    const cur = score()?.diagrams?.find((d) => d.measure === measure && d.tick === tick);
    setDiagramEdit({ measure, tick, text: cur ? diagramText(cur.frets) : "auto", x, y });
  };
  const commitDiagram = async (text: string) => {
    const e = diagramEdit();
    if (!e) return;
    if (await run(api.setFretDiagram(e.measure, e.tick, text))) {
      setDiagramEdit(null);
      setStatus(text.trim() ? `Diagrama puesto en el compás ${e.measure + 1}.` : `Diagrama del compás ${e.measure + 1} quitado.`);
    }
  };

  // ---- fingerings ----------------------------------------------------------------
  const [fingerEdit, setFingerEdit] = createSignal<{ part: number; voice: number; measure: number; start: number; text: string; count: number; x: number; y: number } | null>(null);
  const openFingerEditor = (x = 260, y = 230) => {
    const c = cursor();
    const ev = voiceEvents(score()!.parts[c.part].measures[c.m], c.voice)?.find((e) => e.start === c.start);
    if (ev?.kind !== "note") { setStatus("Elige una nota para ponerle digitación."); return; }
    setFingerEdit({ part: c.part, voice: c.voice, measure: c.m, start: c.start, text: (ev.fingers ?? []).map((f) => f || "-").join(" "), count: ev.pitches!.length, x, y });
  };
  const commitFinger = async (text: string) => {
    const e = fingerEdit();
    if (!e) return;
    if (await run(api.setFingering(e.part, e.voice, e.measure, e.start, text))) {
      setFingerEdit(null);
      setStatus(text.trim() ? "Digitación puesta." : "Digitación quitada.");
    }
  };

  // ---- figured bass -----------------------------------------------------------------
  const [figureEdit, setFigureEdit] = createSignal<{ part: number; voice: number; measure: number; start: number; text: string; x: number; y: number } | null>(null);
  const openFigureEditor = (x = 260, y = 230) => {
    const c = cursor();
    const ev = voiceEvents(score()!.parts[c.part].measures[c.m], c.voice)?.find((e) => e.start === c.start);
    if (ev?.kind !== "note") { setStatus("Elige una nota del bajo para ponerle cifras."); return; }
    setFigureEdit({ part: c.part, voice: c.voice, measure: c.m, start: c.start, text: ev.figures ?? "", x, y });
  };
  const commitFigure = async (text: string) => {
    const e = figureEdit();
    if (!e) return;
    if (await run(api.setFigures(e.part, e.voice, e.measure, e.start, text))) {
      setFigureEdit(null);
      setStatus(text.trim() ? "Bajo cifrado puesto." : "Bajo cifrado quitado.");
    }
  };

  // ---- lyrics -----------------------------------------------------------------
  /** Una sílaba por nota; Espacio avanza, «-» avanza uniendo con guion, Retroceso vuelve atrás. */
  const [lyricEdit, setLyricEdit] = createSignal<{ verse: number; text: string } | null>(null);
  const noteStarts = () => {
    const s = score();
    if (!s) return [];
    const c = cursor();
    return ed.positions().filter((p) => voiceEvents(s.parts[c.part].measures[p.m], c.voice)?.find((e) => e.start === p.start)?.kind === "note");
  };
  const lyricOf = (m: number, start: number, verse: number) =>
    voiceEvents(score()!.parts[cursor().part].measures[m], cursor().voice)?.find((e) => e.start === start)?.lyrics?.find((y) => y.verse === verse);
  const startLyrics = (verse = 0) => {
    const notes = noteStarts();
    if (!notes.length) { setStatus("No hay notas para poner letra."); return; }
    const c = cursor();
    const here = notes.find((p) => p.m === c.m && p.start === c.start) ?? notes.find((p) => p.m > c.m || (p.m === c.m && p.start > c.start)) ?? notes[0];
    setCursor({ ...c, m: here.m, start: here.start });
    setLyricEdit({ verse, text: lyricOf(here.m, here.start, verse)?.text ?? "" });
    setStatus("Letra: escribe la sílaba; Espacio = siguiente nota, «-» = sílaba con guion, «_» = alargar con línea de melisma, Supr (vacío) = quitarla, Retroceso (vacío) = nota anterior, Esc = terminar.");
  };
  const lyricCommit = async (text: string, hyphen: boolean) => {
    const e = lyricEdit();
    if (!e) return;
    const c = cursor();
    const notes = noteStarts();
    const i = notes.findIndex((p) => p.m === c.m && p.start === c.start);
    const prev = i > 0 ? lyricOf(notes[i - 1].m, notes[i - 1].start, e.verse) : undefined;
    const cont = prev?.syllabic === "begin" || prev?.syllabic === "middle";
    const syl = hyphen ? (cont ? "middle" : "begin") : cont ? "end" : "single";
    const t = text.trim();
    if (t || lyricOf(c.m, c.start, e.verse)) {
      if (!(await run(api.setLyric(c.part, c.voice, c.m, c.start, e.verse, t, syl)))) return;
    }
    const next = notes[i + 1];
    if (!next) { setLyricEdit(null); setStatus("Letra: fin de las notas."); return; }
    setCursor({ ...c, m: next.m, start: next.start });
    setLyricEdit({ verse: e.verse, text: lyricOf(next.m, next.start, e.verse)?.text ?? "" });
  };
  /** «_»: la sílaba escrita (o la anterior, si el campo está vacío) se alarga con una línea de melisma sobre la nota siguiente (o la actual). */
  const lyricUnderscore = async (text: string) => {
    const e = lyricEdit();
    if (!e) return;
    const c = cursor();
    const notes = noteStarts();
    const i = notes.findIndex((p) => p.m === c.m && p.start === c.start);
    const t = text.trim();
    let origin = -1;
    let target = i + 1;
    if (t) {
      const prev = i > 0 ? lyricOf(notes[i - 1].m, notes[i - 1].start, e.verse) : undefined;
      const syl = prev?.syllabic === "begin" || prev?.syllabic === "middle" ? "end" : "single";
      if (!(await run(api.setLyric(c.part, c.voice, c.m, c.start, e.verse, t, syl)))) return;
      origin = i;
    } else {
      for (let j = i - 1; j >= 0 && origin < 0; j--) if (lyricOf(notes[j].m, notes[j].start, e.verse)) origin = j;
      target = i;
    }
    if (origin < 0 || target >= notes.length) { setStatus("No hay sílaba que alargar o no hay más notas."); return; }
    const tn = notes[target];
    const tev = voiceEvents(score()!.parts[c.part].measures[tn.m], c.voice)!.find((x) => x.start === tn.start)!;
    const o = notes[origin];
    if (!(await run(api.setLyricExtend(c.part, c.voice, o.m, o.start, e.verse, tn.m, tn.start + tev.ticks)))) return;
    const next = notes[target + 1];
    if (!next) { setLyricEdit(null); setStatus("Letra: fin de las notas."); return; }
    setCursor({ ...c, m: next.m, start: next.start });
    setLyricEdit({ verse: e.verse, text: lyricOf(next.m, next.start, e.verse)?.text ?? "" });
  };
  /** Supr con el campo vacío (o el botón): quita la línea de melisma que pasa por la nota actual o nace en ella. */
  const lyricClearExtend = async () => {
    const ed2 = lyricEdit();
    if (!ed2) return;
    const c = cursor();
    const notes = noteStarts();
    const i = notes.findIndex((p) => p.m === c.m && p.start === c.start);
    for (let j = i; j >= 0; j--) {
      const l = lyricOf(notes[j].m, notes[j].start, ed2.verse);
      if (!l?.extend_to) continue;
      const e = l.extend_to;
      // the line reaches the current note when it ends after the note starts
      if (j === i || e.measure > c.m || (e.measure === c.m && e.tick > c.start)) {
        if (await run(api.setLyricExtend(c.part, c.voice, notes[j].m, notes[j].start, ed2.verse, null, 0))) setStatus("Línea de melisma quitada.");
        return;
      }
      break;
    }
    setStatus("No hay línea de melisma en esta nota.");
  };
  const lyricBack = () => {
    const e = lyricEdit();
    const c = cursor();
    const notes = noteStarts();
    const i = notes.findIndex((p) => p.m === c.m && p.start === c.start);
    if (!e || i <= 0) return;
    const p = notes[i - 1];
    setCursor({ ...c, m: p.m, start: p.start });
    setLyricEdit({ verse: e.verse, text: lyricOf(p.m, p.start, e.verse)?.text ?? "" });
  };

  // ---- texts and rehearsal marks ------------------------------------------
  /** Texto de pentagrama, de sistema o de expresión en la nota del cursor, o la marca de ensayo de su compás. */
  const [textEdit, setTextEdit] = createSignal<{ text: string; kind: TextKind | "rehearsal" } | null>(null);
  const NAMES = { staff: "Texto de pentagrama", system: "Texto de sistema", expression: "Texto de expresión", rehearsal: "Marca de ensayo" };
  const openTextEditor = (kind: TextKind | "rehearsal" = "staff") => {
    if (kind === "rehearsal") {
      const s = ed.score();
      if (!s) return;
      const m = cursor().m;
      setTextEdit({ kind, text: s.parts[0]?.measures[m]?.rehearsal ?? nextRehearsal(s, m) });
      return;
    }
    const ev = ed.cursorEvent();
    if (!ev) { setStatus("Coloca el cursor sobre una nota o un silencio para poner texto."); return; }
    setTextEdit({ kind, text: (kind === "staff" ? ev.text : kind === "system" ? ev.system_text : ev.expression) ?? "" });
  };
  const commitText = async (text: string) => {
    const c = cursor();
    const kind = textEdit()?.kind ?? "staff";
    const edit = kind === "rehearsal" ? api.setRehearsal(c.m, text) : api.setTextOf(c.part, c.voice, c.m, c.start, kind, text);
    if (await run(edit)) {
      setTextEdit(null);
      const female = kind === "rehearsal";
      setStatus(text.trim() ? `${NAMES[kind]} fijad${female ? "a" : "o"}.` : `${NAMES[kind]} borrad${female ? "a" : "o"}.`);
    }
  };

  return {
    chordEdit, setChordEdit, openChordEditor, commitChord,
    diagramEdit, setDiagramEdit, openDiagramEditor, commitDiagram,
    figureEdit, setFigureEdit, openFigureEditor, commitFigure,
    fingerEdit, setFingerEdit, openFingerEditor, commitFinger,
    lyricEdit, setLyricEdit, startLyrics, lyricCommit, lyricUnderscore, lyricClearExtend, lyricBack,
    textEdit, setTextEdit, openTextEditor, commitText,
  };
}

export type TextEntry = ReturnType<typeof createTextEntry>;
