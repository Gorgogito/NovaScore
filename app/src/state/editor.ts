/** Core state of the open score (cursor, selection, input settings) and the editing operations on it. */
import { createMemo, createSignal } from "solid-js";
import { api } from "../api";
import { BASE, KEY_NAMES, LETTER_STEP, pitchFromMidi } from "../constants";
import { drumFromPos, DRUM_KEYS } from "../drum";
import { INSTRUMENTS } from "../instruments";
import { keyAlter, layoutScore } from "../layout";
import { playableStrings, tabPositions } from "../tab";
import { ArticKind, Cursor, displayScore, Jump, Marker, measureLen, ottavaShiftAt, partKeyAt, Pitch, pitchMidi, Score, Selection, soundingPitch, SpannerKind, voiceEvents, keyAt } from "../types";

export function createEditor() {
  const [score, setScore] = createSignal<Score | null>(null);
  const [cursor, setCursor] = createSignal<Cursor>({ part: 0, voice: 0, m: 0, start: 0 });
  const [dur, setDur] = createSignal(5);
  const [dotted, setDotted] = createSignal(false);
  const [pendingAlter, setPendingAlter] = createSignal<number | null>(null);
  const [inputMode, setInputMode] = createSignal(false);
  const [lastMidi, setLastMidi] = createSignal(67);
  const [lastEntered, setLastEntered] = createSignal<Cursor | null>(null);
  /** Other end of a range selection (Shift+arrows / Shift+click). */
  const [anchor, setAnchor] = createSignal<Cursor | null>(null);
  const [status, setStatus] = createSignal("Pulsa N para entrar en modo de entrada de notas.");
  const [dirty, setDirty] = createSignal(false);
  const [newInstrument, setNewInstrument] = createSignal(6);

  // What is drawn: notes under an octave line sit an octave away from where they sound.
  const shown = createMemo(() => (score() ? displayScore(score()!) : null));
  const layout = createMemo(() => (shown() ? layoutScore(shown()!) : null));
  const ticks = () => Math.round(BASE[dur()] * (dotted() ? 1.5 : 1));

  const apply = (s: Score, markDirty = true) => {
    setScore(s);
    if (markDirty) setDirty(true);
    // Keep the cursor on a valid event.
    const c = cursor();
    const part = Math.min(c.part, s.parts.length - 1);
    const m = Math.min(c.m, s.parts[part].measures.length - 1);
    const evs = voiceEvents(s.parts[part].measures[m], c.voice);
    const ev = evs ? (evs.find((e) => e.start <= c.start && c.start < e.start + e.ticks) ?? evs[0]) : null;
    setCursor({ part, voice: c.voice, m, start: ev ? ev.start : 0 });
  };

  /** Apply the score a core command returns; `false` (with the error in the status bar) when it fails. */
  const run = async (p: Promise<Score>, markDirty = true) => {
    try {
      apply(await p, markDirty);
      return true;
    } catch (e) {
      setStatus(String(e));
      return false;
    }
  };

  const goToStart = () => setCursor({ part: 0, voice: 0, m: 0, start: 0 });

  /** Event under the cursor in the active voice. */
  const cursorEvent = () => {
    const s = score();
    if (!s) return undefined;
    const c = cursor();
    return voiceEvents(s.parts[c.part].measures[c.m], c.voice)?.find((e) => e.start === c.start);
  };

  // ---- cursor movement -------------------------------------------------
  const positions = () => {
    const s = score()!;
    const v = cursor().voice;
    // A measure without this voice still offers one position (start 0) to enter notes.
    return s.parts[cursor().part].measures.flatMap((m, mi) => (voiceEvents(m, v) ?? [{ start: 0 }]).map((e) => ({ m: mi, start: e.start })));
  };
  const move = (delta: number) => {
    const list = positions();
    const c = cursor();
    const i = list.findIndex((p) => p.m === c.m && p.start === c.start);
    const n = list[Math.max(0, Math.min(list.length - 1, i + delta))];
    setCursor({ ...c, ...n });
  };
  /** Move the cursor; with Shift the range between the anchor and the cursor is selected. */
  const moveWithSelection = (delta: number, extend: boolean) => {
    if (extend) {
      if (!anchor()) setAnchor(cursor());
    } else {
      setAnchor(null);
    }
    move(delta);
  };

  const selection = createMemo<Selection | null>(() => {
    const a = anchor();
    const c = cursor();
    if (!a || a.part !== c.part || a.voice !== c.voice) return null;
    const lo = a.m * 100000 + a.start <= c.m * 100000 + c.start ? a : c;
    const hi = lo === a ? c : a;
    return { part: c.part, voice: c.voice, from: { m: lo.m, start: lo.start }, to: { m: hi.m, start: hi.start } };
  });

  /** The selected range, or the cursor event alone. */
  const currentRange = () => selection() ?? { part: cursor().part, voice: cursor().voice, from: { m: cursor().m, start: cursor().start }, to: { m: cursor().m, start: cursor().start } };

  // ---- note entry --------------------------------------------------------
  /** Keys and clicks give written pitches; a transposing instrument stores the sounding one. */
  const toSounding = (part: number, p: Pitch): Pitch => soundingPitch(p, score()!.parts[part].transpose);
  const keyFifths = (part: number, m: number) => partKeyAt(score()!, score()!.parts[part], m);
  const pitchFor = (step: number, alterOverride: number | null): Pitch => {
    const alter = alterOverride ?? keyAlter(keyFifths(cursor().part, cursor().m), step);
    let best: Pitch = { step, alter, octave: 4 };
    let bestD = Infinity;
    for (let o = 0; o <= 8; o++) {
      const p = { step, alter, octave: o };
      const d = Math.abs(pitchMidi(toSounding(cursor().part, p)) - lastMidi());
      if (d < bestD) {
        bestD = d;
        best = p;
      }
    }
    return best;
  };

  const enterSounding = async (p: Pitch): Promise<boolean> => {
    const c = cursor();
    try {
      const r = await api.enterNote(c.part, c.voice, c.m, c.start, ticks(), p);
      setScore(r.score);
      setDirty(true);
      setLastEntered(c);
      setCursor({ ...c, m: r.measure, start: r.start });
      setLastMidi(pitchMidi(p));
      setPendingAlter(null);
      return true;
    } catch (e) {
      setStatus(String(e));
      return false;
    }
  };
  const enter = (written: Pitch) => enterSounding(toSounding(cursor().part, written));

  /** A note letter typed in input mode (a drum on percussion staves). */
  const enterLetter = async (letter: string) => {
    if (!inputMode()) return;
    if (score()!.parts[cursor().part].percussion && letter in DRUM_KEYS) await enter(pitchFromMidi(DRUM_KEYS[letter]));
    else await enter(pitchFor(LETTER_STEP[letter], pendingAlter()));
  };

  const enterRest = async () => {
    const c = cursor();
    try {
      const r = await api.enterRest(c.part, c.voice, c.m, c.start, ticks());
      setScore(r.score);
      setDirty(true);
      setCursor({ ...c, m: r.measure, start: r.start });
    } catch (e) {
      setStatus(String(e));
    }
  };

  const toggleInputMode = () => {
    setInputMode(!inputMode());
  };
  /** The N key also explains the mode it just entered. */
  const toggleInputModeByKey = () => {
    setInputMode(!inputMode());
    setStatus(inputMode() ? "Modo entrada: A–G notas, Mayús+letra acorde, T ligadura, 0 silencio, 3–7 duración, . puntillo, + − alteraciones." : "Modo selección.");
  };

  const toggleAlter = (alter: number) => setPendingAlter(pendingAlter() === alter ? null : alter);

  /** The note that chord/tie commands act on: the selected note, else the last one entered. */
  const targetNote = (): Cursor | null => {
    const s = score()!;
    const isNote = (c: Cursor) => (s.parts[c.part]?.measures[c.m] ? voiceEvents(s.parts[c.part].measures[c.m], c.voice) : null)?.find((e) => e.start === c.start)?.kind === "note";
    if (isNote(cursor())) return cursor();
    const l = lastEntered();
    return l && isNote(l) ? l : null;
  };

  /** Shift+letter: add a pitch above the target note's top pitch. */
  const addToChord = async (step: number) => {
    const t = targetNote();
    if (!t) return;
    const ev = voiceEvents(score()!.parts[t.part].measures[t.m], t.voice)?.find((e) => e.start === t.start);
    if (ev?.kind !== "note") return;
    const top = Math.max(...ev.pitches.map(pitchMidi));
    const alter = pendingAlter() ?? keyAlter(keyFifths(t.part, t.m), step);
    let p: Pitch | null = null;
    for (let o = 0; o <= 8 && !p; o++) {
      const cand = toSounding(t.part, { step, alter, octave: o });
      if (pitchMidi(cand) > top) p = cand;
    }
    if (!p) return;
    if (await run(api.addPitch(t.part, t.voice, t.m, t.start, p))) {
      setPendingAlter(null);
      setLastMidi(pitchMidi(p));
    }
  };

  const toggleTie = async () => {
    const t = targetNote();
    if (t) await run(api.toggleTie(t.part, t.voice, t.m, t.start));
  };

  const deleteAtCursor = () => run(api.deleteEvent(cursor().part, cursor().voice, cursor().m, cursor().start));
  const deleteBackwards = async () => {
    await deleteAtCursor();
    move(-1);
  };

  // ---- expression marks, repeats and jumps ---------------------------------
  const addSpanner = async (kind: SpannerKind) => {
    const r = currentRange();
    const evs = (m: number) => voiceEvents(score()!.parts[r.part].measures[m], r.voice) ?? [];
    const toEv = evs(r.to.m).find((e) => e.start === r.to.start);
    if (!toEv) return;
    const start = { measure: r.from.m, tick: r.from.start };
    let end: { measure: number; tick: number };
    if (kind === "slur") {
      // A slur joins two notes: the last selected one, or the next event after a single one.
      if (r.from.m === r.to.m && r.from.start === r.to.start) {
        const list = positions();
        const i = list.findIndex((p) => p.m === r.to.m && p.start === r.to.start);
        const nxt = list[i + 1];
        if (!nxt) {
          setStatus("No hay una nota siguiente para cerrar la ligadura.");
          return;
        }
        end = { measure: nxt.m, tick: nxt.start };
      } else {
        end = { measure: r.to.m, tick: r.to.start };
      }
    } else {
      end = { measure: r.to.m, tick: toEv.start + toEv.ticks };
      if (end.tick > measureLen(score()!, end.measure)) end.tick = measureLen(score()!, end.measure);
    }
    if (await run(api.toggleSpanner(r.part, kind, r.voice, start, end))) {
      setStatus(
        kind === "slur" ? "Ligadura de expresión (S de nuevo la quita)"
        : kind === "crescendo" ? "Crescendo (< de nuevo lo quita)"
        : kind === "decrescendo" ? "Decrescendo (> de nuevo lo quita)"
        : kind === "pedal" ? "Pedal (púlsalo otra vez sobre lo mismo para quitarlo)"
        : kind === "trill" ? "Trino (suena alternando con la nota superior)"
        : "Octava (púlsala otra vez sobre lo mismo para quitarla): las notas suenan desplazadas",
      );
    }
  };
  /** Dynamic marking at the cursor event; pressing the same one again removes it. */
  const setDynamic = async (name: string) => {
    const c = cursor();
    await run(api.setDynamic(c.part, c.voice, c.m, c.start, name));
  };
  /** Articulation on every note of the selection (or the cursor note). */
  const toggleArtic = async (kind: ArticKind) => {
    const r = currentRange();
    await run(api.toggleArticulation(r.part, r.voice, { measure: r.from.m, tick: r.from.start }, { measure: r.to.m, tick: r.to.start }, kind));
  };
  /** First (mask 1) or second (mask 2) ending over the measures of the selection. */
  const addVolta = async (mask: number) => {
    const r = currentRange();
    const end = { measure: r.to.m, tick: measureLen(score()!, r.to.m) };
    if (await run(api.toggleSpanner(0, "volta", 0, { measure: r.from.m, tick: 0 }, end, mask))) {
      setStatus("Casilla creada: añade la repetición «:|» al final de la primera casilla. Púlsala otra vez para quitarla.");
    }
  };
  const toggleRepeat = (start: boolean) => run(api.toggleRepeat(cursor().m, start));
  const toggleMarker = (marker: Marker) => run(api.toggleMarker(cursor().m, marker));
  const setJump = (jump: Jump) => run(api.setJump(cursor().m, jump));
  const removeSpanners = async () => {
    const r = currentRange();
    const toEv = voiceEvents(score()!.parts[r.part].measures[r.to.m], r.voice)?.find((e) => e.start === r.to.start);
    const end = { measure: r.to.m, tick: (toEv?.start ?? r.to.start) + (toEv?.ticks ?? 0) };
    await run(api.removeSpanners(r.part, r.voice, { measure: r.from.m, tick: r.from.start }, end));
  };

  // ---- voices, tuplets, transposition ---------------------------------------
  /** Switch the active voice (0-3), keeping the cursor on the same beat when possible. */
  const setVoice = (v: number) => {
    const c = cursor();
    const evs = voiceEvents(score()!.parts[c.part].measures[c.m], v);
    const ev = evs?.find((e) => e.start <= c.start && c.start < e.start + e.ticks) ?? evs?.[0];
    setCursor({ ...c, voice: v, start: ev ? ev.start : 0 });
    setStatus(`Voz ${v + 1}`);
  };

  /** Turn the selected note or rest into a tuplet (3:2 triplet by default). */
  const makeTuplet = async (actual: number, normal: number) => {
    const c = cursor();
    const ev = cursorEvent();
    if (!ev) return;
    if (await run(api.makeTuplet(c.part, c.voice, c.m, c.start, actual, normal))) {
      // Typing now fills the slots: select the written value of one slot.
      const slot = (ev.ticks / actual) * actual / normal;
      const key = Object.entries(BASE).find(([, v]) => v === slot)?.[0];
      if (key) {
        setDur(Number(key));
        setDotted(false);
      }
      setStatus(`Tuplet ${actual}:${normal} — escribe las notas de cada hueco (o Ctrl+0 para quitarlo)`);
    }
  };
  const clearTuplet = async () => {
    const c = cursor();
    await run(api.clearTuplet(c.part, c.voice, c.m, c.start));
  };

  const transpose = async (semi: number) => {
    const c = cursor();
    if (cursorEvent()?.kind !== "note") return;
    if (await run(api.transpose(c.part, c.voice, c.m, c.start, semi))) {
      const e = cursorEvent();
      if (e?.kind === "note") setLastMidi(pitchMidi(e.pitches[e.pitches.length - 1]));
    }
  };

  /** Transponer: toda la pieza o desde el compás del cursor hasta el final, con armadura y cifrado. */
  const [transposeScope, setTransposeScope] = createSignal<"all" | "from">("all");
  const transposeRange = async (semi: number) => {
    const s = score()!;
    const last = Math.max(...s.parts.map((p) => p.measures.length)) - 1;
    const from = transposeScope() === "all" ? 0 : cursor().m;
    if (await run(api.transposeRange(from, last, semi))) {
      const f = keyAt(score()!, last);
      setStatus(`Transpuesto ${semi > 0 ? "+" : ""}${semi} semitono${Math.abs(semi) > 1 ? "s" : ""} ${from === 0 ? "en toda la pieza" : `desde el compás ${from + 1}`}: armadura y cifrado incluidos (tonalidad final ${KEY_NAMES[f + 7] ?? f}). Ctrl+Z lo deshace.`);
    }
  };

  // ---- mouse -----------------------------------------------------------------
  const onPick = async (part: number, voice: number, m: number, start: number, pos: number | null, extend = false) => {
    const c = cursor();
    if (extend && c.part === part && c.voice === voice) {
      if (!anchor()) setAnchor(c);
      setCursor({ part, voice, m, start });
      return;
    }
    setAnchor(null);
    setCursor({ part, voice, m, start });
    if (inputMode() && pos !== null) {
      const s = score()!;
      if (s.parts[part].percussion) {
        await enter(pitchFromMidi(drumFromPos(pos)));
        return;
      }
      const bottom = s.parts[part].clef === "treble" ? 30 : 18;
      const idx = bottom + pos;
      const step = ((idx % 7) + 7) % 7;
      // A click is a written position: under an octave line the note sounds shifted.
      const p: Pitch = { step, alter: pendingAlter() ?? keyAlter(keyFifths(part, m), step), octave: Math.floor(idx / 7) + ottavaShiftAt(s.parts[part], m, start) };
      await enter(p);
    }
  };

  /** Clic en un número de la tablatura: pasa esa nota a la siguiente cuerda en la que se puede tocar. */
  const cycleString = async (part: number, voice: number, m: number, start: number, midi: number) => {
    const s = score()!;
    const tuning = s.parts[part].tuning;
    if (!tuning) return;
    const ev = voiceEvents(s.parts[part].measures[m], voice)?.find((e) => e.start === start);
    if (ev?.kind !== "note") return;
    const idx = ev.pitches.findIndex((p) => pitchMidi(p) === midi);
    const current = tabPositions(s, part, voice).get(`${m}:${start}`)?.[idx]?.string ?? 0;
    const options = playableStrings(tuning, midi);
    if (!options.length) { setStatus("Esa nota no se puede tocar con esta afinación."); return; }
    // the first click on a note selects it; the next ones move it to another string
    const c = cursor();
    if (c.part !== part || c.voice !== voice || c.m !== m || c.start !== start) {
      setCursor({ part, voice, m, start });
      return;
    }
    const next = options[(options.indexOf(current) + 1) % options.length];
    if (await run(api.setString(part, voice, m, start, midi, next))) setStatus(`Nota movida a la cuerda ${next} (se conserva al guardar).`);
  };

  // ---- instruments -------------------------------------------------------------
  const selectPart = (part: number) => {
    const c = cursor();
    const evs = voiceEvents(score()!.parts[part].measures[c.m], c.voice);
    const ev = evs ? (evs.find((e) => e.start <= c.start && c.start < e.start + e.ticks) ?? evs[0]) : null;
    setCursor({ ...c, part, start: ev ? ev.start : 0 });
  };
  const addInstrument = async () => {
    const ins = INSTRUMENTS[newInstrument()];
    if (await run(api.addPart(ins.name, ins.clef, ins.program, ins.percussion ?? false, ins.transpose, ins.tuning))) selectPart(score()!.parts.length - 1);
  };

  return {
    score, cursor, setCursor, dur, setDur, dotted, setDotted, pendingAlter, setPendingAlter, inputMode, setInputMode,
    setLastMidi, status, setStatus, dirty, setDirty, newInstrument, setNewInstrument, transposeScope, setTransposeScope,
    shown, layout, ticks, selection, apply, run, goToStart, cursorEvent, positions, move, moveWithSelection,
    enterSounding, enterLetter, enterRest, toggleInputMode, toggleInputModeByKey, toggleAlter, targetNote, addToChord, toggleTie,
    deleteAtCursor, deleteBackwards, addSpanner, setDynamic, toggleArtic, addVolta, toggleRepeat, toggleMarker, setJump, removeSpanners,
    setVoice, makeTuplet, clearTuplet, transpose, transposeRange, onPick, cycleString, selectPart, addInstrument,
  };
}

export type Editor = ReturnType<typeof createEditor>;
