/** Core state of the open score (cursor, selection, input settings) and the editing operations on it. */
import type { AdjustPatch, Frame } from "../types";
import { batch, createMemo, createSignal } from "solid-js";
import { api, type Pasted, type PitchEdit } from "../api";
import { BASE, dotsFit, dottedTicks, KEY_NAMES, LETTER_STEP, pitchFromMidi } from "../constants";
import { drumFromPos, DRUM_KEYS } from "../drum";
import { spellMidi } from "../spell";
import { INSTRUMENTS, stavesOf } from "../instruments";
import { baseOf, bottomLineIndex, diatonic, keyAlter } from "../layout";
import { layoutEngraved, layoutOnPage } from "../pages";
import { stackPages } from "../paginate";
import { itemOf, refreshMark, type Item } from "../adjust";
import { existingRefs, eventsOf, findEvent, firstOfParts, lanesOf, mainLanes, makeSelection, Mark, rangeRefs, refKey, Selection, sortRefs, toRef, type EventRef } from "../selection";
import { playableStrings, tabPositions } from "../tab";
import { instruments, partView, PartLayout, ArticKind, BeamMode, StemDir, EffectKind, GuitarKind, GraceKind, HoldKind, clefAt, Cursor, displayScore, Jump, Marker, measureLen, measureNumber, notatedTicks, ottavaShiftAt, partKeyAt, transposeAt, Pitch, pitchMidi, Score, soundingPitch, SpannerKind, voiceEvents, keyAt, writtenPitch } from "../types";

export function createEditor() {
  const [score, setScore] = createSignal<Score | null>(null);
  const [cursor, setCursorRaw] = createSignal<Cursor>({ part: 0, voice: 0, m: 0, start: 0 });
  const [dur, setDur] = createSignal(5);
  const [dots, setDots] = createSignal(0);
  const [pendingAlter, setPendingAlter] = createSignal<number | null>(null);
  const [inputMode, setInputMode] = createSignal(false);
  const [lastMidi, setLastMidi] = createSignal(67);
  const [lastEntered, setLastEntered] = createSignal<Cursor | null>(null);
  /** Other end of a range selection (Shift+arrows / Shift+click). */
  const [anchor, setAnchor] = createSignal<Cursor | null>(null);
  /** The range covers every voice even if both ends are in the same one (a whole measure, everything). */
  const [allVoices, setAllVoices] = createSignal(false);
  /** Events picked one by one with Ctrl+click. */
  const [picked, setPicked] = createSignal<EventRef[]>([]);
  /** A slur, dynamic, text... picked with the mouse. */
  const [mark, setMark] = createSignal<Mark | null>(null);
  /** One note of a chord, picked on its head or with Alt+arrows. */
  const [chosen, setChosen] = createSignal<{ at: string; midi: number } | null>(null);
  /** One grace note of the cursor event, picked with the mouse or Alt+←/→. */
  const [grace, setGrace] = createSignal<{ at: string; index: number } | null>(null);
  const clearSelection = () => {
    setChosen(null);
    setGrace(null);
    setAnchor(null);
    setAllVoices(false);
    setPicked([]);
    setMark(null);
  };
  /** Jumping somewhere else drops the selection. */
  const setCursor = (c: Cursor) => {
    clearSelection();
    setCursorRaw(c);
  };
  const [status, setStatus] = createSignal("Pulsa N para entrar en modo de entrada de notas.");
  const [dirty, setDirty] = createSignal(false);
  const [newInstrument, setNewInstrument] = createSignal(5);

  // ---- the view of a part ----------------------------------------------------
  // The part on screen is always the one of the instrument under the cursor: moving to another instrument turns the page.
  const [partMode, setPartMode] = createSignal(false);
  const viewStaves = createMemo<number[] | undefined>(
    () => {
      const s = score();
      return partMode() && s ? instruments(s).find((r) => r.includes(cursor().part)) : undefined;
    },
    undefined,
    { equals: (a, b) => a?.join() === b?.join() },
  );
  /** The score as it is read on screen: the part has its own adjustments, breaks, page and name. */
  const viewed = createMemo(() => (score() && viewStaves() ? partView(score()!, viewStaves()!) : score()));
  /** First staff of the part on screen, or `null` for the full score. */
  const viewPart = () => viewStaves()?.[0] ?? null;
  /** Change what the part on screen has of its own. */
  const setPartLayout = (patch: PartLayout) => {
    const part = viewPart();
    return part === null ? Promise.resolve(false) : run(api.setPartLayout(part, { ...score()!.parts[part].excerpt, ...patch }));
  };

  // What is drawn: notes under an octave line sit an octave away from where they sound.
  const shown = createMemo(() => (viewed() ? displayScore(viewed()!) : null));
  // page view shows the pages as they print; the continuous one, every system one after another
  const [pageView, setPageViewSignal] = createSignal(localStorage.getItem("novascore.pageView") !== "0");
  const setPageView = (on: boolean) => {
    localStorage.setItem("novascore.pageView", on ? "1" : "0");
    setPageViewSignal(on);
  };
  const layout = createMemo(() => {
    if (!shown()) return null;
    const only = viewStaves();
    // runs of rests open up while notes are being entered
    const opts = only ? { only, multiRests: !score()!.parts[only[0]]?.excerpt?.no_multi_rests && !inputMode() } : {};
    if (!pageView()) return layoutEngraved(shown()!, undefined, opts);
    const { layout, page } = layoutOnPage(shown()!, opts);
    return stackPages(layout, page);
  });
  const ticks = () => dottedTicks(BASE[dur()], dots());

  // in one batch: a score that got shorter must never be seen with the old cursor
  const apply = (s: Score, markDirty = true) => batch(() => {
    setMark(null);
    setScore(s);
    if (markDirty) setDirty(true);
    // Keep the cursor on a valid event.
    const c = cursor();
    const part = Math.min(c.part, s.parts.length - 1);
    const m = Math.min(c.m, s.parts[part].measures.length - 1);
    const evs = voiceEvents(s.parts[part].measures[m], c.voice);
    const ev = evs ? (evs.find((e) => e.start <= c.start && c.start < e.start + e.ticks) ?? evs[0]) : null;
    setCursorRaw({ part, voice: c.voice, m, start: ev ? ev.start : 0 });
    const a = anchor();
    if (a && (a.part >= s.parts.length || a.m >= s.parts[a.part].measures.length)) clearSelection();
  });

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

  // ---- one note of a chord ------------------------------------------------
  const place = (c: Cursor) => `${c.part}:${c.voice}:${c.m}:${c.start}`;
  const chordPitches = () => {
    const ev = cursorEvent();
    return ev?.kind === "note" && ev.pitches.length > 1 ? ev.pitches.map(pitchMidi) : null;
  };
  /** Sounding MIDI of the chosen note; `null` means the whole chord. */
  const chosenPitch = (): number | null => {
    const ch = chosen();
    if (!ch || inputMode() || many() || ch.at !== place(cursor())) return null;
    return chordPitches()?.includes(ch.midi) ? ch.midi : null;
  };
  const chosenIndex = () => {
    const one = chosenPitch();
    return one === null ? null : chordPitches()!.indexOf(one);
  };
  /** Index of the chosen grace note of the cursor event; `null` when the note itself is meant. */
  const chosenGrace = (): number | null => {
    const ch = grace();
    const ev = cursorEvent();
    if (!ch || inputMode() || many() || ch.at !== place(cursor()) || ev?.kind !== "note") return null;
    return ch.index < (ev.grace?.length ?? 0) ? ch.index : null;
  };
  const chooseGrace = (index: number) => {
    setChosen(null);
    setGrace({ at: place(cursor()), index });
    setStatus("Nota de adorno elegida: ↑ ↓, las letras y las alteraciones cambian su altura; Supr la quita.");
  };
  /** Alt+←/→: walk from the note through its grace notes and back. */
  const stepGrace = (delta: number) => {
    const ev = cursorEvent();
    const n = ev?.kind === "note" ? (ev.grace?.length ?? 0) : 0;
    if (!n || inputMode() || many()) return;
    const next = (chosenGrace() ?? n) + delta;
    if (next >= n) setGrace(null);
    else chooseGrace(Math.max(0, next));
  };
  const editGrace = async (edit: PitchEdit) => {
    const c = cursor();
    const index = chosenGrace();
    if (index !== null) await run(api.editGrace(c.part, c.voice, c.m, c.start, index, edit));
  };
  /** A grace note before the selected note (or the last one entered), on the same pitch. */
  const addGrace = async (kind: GraceKind) => {
    const t = targetNote();
    if (!t) {
      setStatus("Elige primero una nota: el adorno va delante de ella.");
      return;
    }
    if (!(await run(api.addGrace(t.part, t.voice, t.m, t.start, kind))) || inputMode()) return;
    setCursor(t);
    const ev = cursorEvent();
    if (ev?.kind === "note") chooseGrace((ev.grace?.length ?? 1) - 1);
  };
  const toggleGraceSlur = async () => {
    const c = cursor();
    const index = chosenGrace();
    if (await run(api.toggleGraceSlur(c.part, c.voice, c.m, c.start)) && index !== null) setGrace({ at: place(c), index });
  };
  const choosePitch = (midi: number) => {
    setChosen({ at: place(cursor()), midi });
    setStatus("Nota del acorde elegida: Supr la quita; ↑ ↓, las alteraciones y J actúan solo sobre ella.");
  };
  /** Alt+arrows: walk through the notes of the chord. */
  const stepInChord = (delta: number) => {
    const list = chordPitches();
    if (!list || inputMode() || many()) return;
    const now = chosenPitch();
    const i = now === null ? (delta > 0 ? 0 : list.length - 1) : Math.max(0, Math.min(list.length - 1, list.indexOf(now) + delta));
    choosePitch(list[i]);
  };
  /** The head clicked, as a staff position above the bottom line. */
  const pitchAtPos = (c: Cursor, pos: number): number | null => {
    const s = score()!;
    if (s.parts[c.part].percussion) return null;
    const ev = voiceEvents(s.parts[c.part].measures[c.m], c.voice)?.find((e) => e.start === c.start);
    const drawn = voiceEvents(shown()!.parts[c.part].measures[c.m], c.voice)?.find((e) => e.start === c.start);
    if (ev?.kind !== "note" || drawn?.kind !== "note" || ev.pitches.length < 2) return null;
    const bottom = bottomLineIndex(clefAt(s.parts[c.part], c.m, c.start));
    const far = drawn.pitches.map((p) => Math.abs(diatonic(p) - bottom - pos));
    const best = Math.min(...far);
    return best <= 1 ? pitchMidi(ev.pitches[far.indexOf(best)]) : null;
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
    setChosen(null);
    setGrace(null);
    setCursorRaw({ ...c, ...n });
  };
  /** Move the cursor; with Shift the range between the anchor and the cursor is selected. */
  const moveWithSelection = (delta: number, extend: boolean) => {
    if (extend) {
      setPicked([]);
      setMark(null);
      if (!anchor()) setAnchor(cursor());
    } else {
      clearSelection();
    }
    move(delta);
  };

  const selection = createMemo<Selection | null>(() => {
    const s = score();
    if (!s) return null;
    if (picked().length) return makeSelection(existingRefs(s, picked()));
    const a = anchor();
    return a ? makeSelection(rangeRefs(s, a, cursor(), allVoices())) : null;
  });

  /** The selection when it is more than one event, or one that is not under the cursor: edits then act on all of it. */
  const many = () => {
    const sel = selection();
    if (!sel || (sel.refs.length === 1 && refKey(sel.refs[0]) === refKey(toRef(cursor())))) return null;
    return sel;
  };
  /** The range of one voice the selection covers, or the cursor event alone. */
  const currentRange = () => {
    const c = cursor();
    const lane = selection() ? lanesOf(selection()!.refs)[0] : null;
    const first = lane?.first ?? toRef(c);
    const last = lane?.last ?? toRef(c);
    return { part: first.part, voice: first.voice, from: { m: first.measure, start: first.start }, to: { m: last.measure, start: last.start } };
  };

  // ---- selecting -------------------------------------------------------------
  const cursorAt = (r: EventRef): Cursor => ({ part: r.part, voice: r.voice, m: r.measure, start: r.start });
  const announce = () => {
    const sel = selection();
    if (!sel) return;
    const parts = new Set(sel.refs.map((r) => r.part)).size;
    const measures = new Set(sel.refs.map((r) => r.measure)).size;
    setStatus(`Selección: ${sel.refs.length} elemento${sel.refs.length > 1 ? "s" : ""} en ${measures} ${measures > 1 ? "compases" : "compás"} y ${parts} instrumento${parts > 1 ? "s" : ""}.`);
  };
  const selectRange = (from: Cursor, to: Cursor) => {
    clearSelection();
    setAllVoices(true);
    setAnchor(from);
    setCursorRaw(to);
    announce();
  };
  /** Whole measures of one part (all its voices). */
  const selectMeasure = (part = cursor().part, m = cursor().m) => {
    const evs = eventsOf(score()!, part, 0, m);
    if (evs.length) selectRange({ part, voice: 0, m, start: evs[0].start }, { part, voice: 0, m, start: evs[evs.length - 1].start });
  };
  const selectAll = () => {
    const s = score()!;
    // in the view of a part, everything is everything of that part
    const part = viewStaves()?.[viewStaves()!.length - 1] ?? s.parts.length - 1;
    const m = s.parts[part].measures.length - 1;
    const evs = eventsOf(s, part, 0, m);
    selectRange({ part: viewStaves()?.[0] ?? 0, voice: 0, m: 0, start: 0 }, { part, voice: 0, m, start: evs[evs.length - 1].start });
  };
  /** Grow or shrink the selection by one staff. */
  const extendStaff = (delta: number) => {
    const s = score()!;
    const c = cursor();
    const part = c.part + delta;
    if (part < 0 || part >= s.parts.length || (viewStaves() && !viewStaves()!.includes(part))) return;
    const covering = (v: number) => eventsOf(s, part, v, c.m).find((e) => e.start <= c.start && c.start < e.start + e.ticks);
    const voice = covering(c.voice) ? c.voice : 0;
    const ev = covering(voice);
    if (!ev) return;
    setPicked([]);
    setMark(null);
    if (!anchor()) setAnchor(c);
    setAllVoices(true);
    setCursorRaw({ part, voice, m: c.m, start: ev.start });
    announce();
  };
  /** Extend to the first or last event of the current voice. */
  const extendToEnd = (toStart: boolean) => {
    const list = positions();
    const c = cursor();
    setPicked([]);
    setMark(null);
    if (!anchor()) setAnchor(c);
    setCursorRaw({ ...c, ...list[toStart ? 0 : list.length - 1] });
    announce();
  };
  /** Ctrl+click: add an event to the selection, or take it out. */
  const togglePicked = (r: EventRef) => {
    const base = selection()?.refs ?? [toRef(cursor())];
    const has = base.some((x) => refKey(x) === refKey(r));
    const next = has ? base.filter((x) => refKey(x) !== refKey(r)) : sortRefs([...base, r]);
    clearSelection();
    setPicked(next);
    setCursorRaw(cursorAt(has && next.length ? next[next.length - 1] : r));
    if (next.length) announce();
    else setStatus("Selección vacía.");
  };
  /** Change how elements are drawn by hand; the mark picked stays picked. */
  const adjust = async (items: Item[], patch: AdjustPatch) => {
    const m = mark();
    if (!(await run(api.setAdjust(items, patch, viewPart())))) return;
    if (m) setMark(refreshMark(viewed()!, m));
  };
  const adjustMark = (m: Mark, patch: AdjustPatch) => {
    setMark(m);
    // a frame stays between its systems
    return m.type === "frame" ? undefined : adjust([itemOf(m)], patch);
  };
  const selectMark = (m: Mark) => {
    clearSelection();
    setMark(m);
    const names: Partial<Record<SpannerKind, string>> = { slur: "Ligadura de expresión", volta: "Casilla", crescendo: "Regulador", decrescendo: "Regulador" };
    const kind = m.type === "spanner" ? m.spanner.kind : null;
    const hairpin = kind === "crescendo" || kind === "decrescendo";
    const what = kind ? (names[kind] ?? "Línea") : m.type === "dynamic" ? "Dinámica" : m.type === "rehearsal" ? "Marca de ensayo" : "Texto";
    const ending = hairpin || what === "Texto" ? "seleccionado" : "seleccionada";
    // it is also what the properties panel shows
    if (m.type === "frame") setStatus("Marco seleccionado: su texto y altura están en Propiedades; Supr lo quita.");
    else setStatus(`${what} ${ending}: arrastra o usa las flechas para mover; Supr ${ending === "seleccionado" ? "lo" : "la"} borra.`);
  };
  /** Change the frame picked, which stays picked. */
  const setFrame = async (measure: number, frame: Frame) => {
    if (await run(api.setFrame(measure, frame))) setMark({ type: "frame", measure });
  };
  /** Put a text frame before the measure under the cursor, or pick the one that is there; `false` if there is none. */
  const insertFrame = async () => {
    const measure = cursor().m;
    if (measure === 0) {
      setStatus("Antes del primer compás ya está el título: elige un compás posterior.");
      return false;
    }
    if (!score()!.parts[0].measures[measure].frame && !(await run(api.setFrame(measure, { height: 100, text: "Texto" })))) return false;
    selectMark({ type: "frame", measure });
    return true;
  };
  /** Remove the mark picked with the mouse; `false` when there is none. */
  const deleteMark = async () => {
    const m = mark();
    if (!m) return false;
    if (m.type === "frame") await run(api.setFrame(m.measure, null));
    else if (m.type === "rehearsal") await run(api.setRehearsal(m.measure, ""));
    else if (m.type === "spanner") await run(api.toggleSpanner(m.part, m.spanner.kind, m.spanner.voice, m.spanner.start, m.spanner.end, m.spanner.endings));
    else if (m.type === "dynamic") await run(api.setDynamic(m.ref.part, m.ref.voice, m.ref.measure, m.ref.start, null));
    else if (m.type === "system" || m.type === "expression") await run(api.setTextOf(m.ref.part, m.ref.voice, m.ref.measure, m.ref.start, m.type, ""));
    else await run(api.setText(m.ref.part, m.ref.voice, m.ref.measure, m.ref.start, ""));
    return true;
  };

  // ---- note entry --------------------------------------------------------
  /** Keys and clicks give written pitches; a transposing instrument stores the sounding one. */
  const readAt = (part: number, m: number) => transposeAt(viewed()!, score()!.parts[part], m);
  const toSounding = (part: number, p: Pitch, m = cursor().m): Pitch => soundingPitch(p, readAt(part, m));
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

  /** Notes played on a MIDI keyboard. As with the letters, what is played is the note to be written. */
  const enterMidi = async (notes: number[]) => {
    const s = score();
    if (!s || !notes.length) return;
    if (!inputMode()) {
      setStatus("Pulsa N para escribir con el teclado MIDI.");
      return;
    }
    const c = cursor();
    const part = s.parts[c.part];
    const pitches = notes.map((n) => (part.percussion ? pitchFromMidi(n) : toSounding(c.part, spellMidi(n, keyFifths(c.part, c.m)))));
    try {
      const r = await api.enterChord(c.part, c.voice, c.m, c.start, ticks(), pitches);
      batch(() => {
        setScore(r.score);
        setDirty(true);
        setLastEntered(c);
        setCursor({ ...c, m: r.measure, start: r.start });
      });
      setLastMidi(pitchMidi(pitches[pitches.length - 1]));
      setPendingAlter(null);
    } catch (e) {
      setStatus(String(e));
    }
  };

  /** A note letter typed in input mode (a drum on percussion staves). */
  const enterLetter = async (letter: string) => {
    const index = chosenGrace();
    const ev = cursorEvent();
    if (index !== null && ev?.kind === "note") {
      // the grace note moves to that letter, in the octave nearest to where it is
      const c = cursor();
      const step = LETTER_STEP[letter];
      const near = pitchMidi(ev.grace![index].pitches[0]);
      const alter = keyAlter(keyFifths(c.part, c.m), step);
      const options = Array.from({ length: 9 }, (_, octave) => toSounding(c.part, { step, alter, octave }));
      await editGrace({ set: options.reduce((a, b) => (Math.abs(pitchMidi(b) - near) < Math.abs(pitchMidi(a) - near) ? b : a)) });
      return;
    }
    if (!inputMode()) return;
    if (score()!.parts[cursor().part].percussion && letter in DRUM_KEYS) await enter(pitchFromMidi(DRUM_KEYS[letter]));
    else await enter(pitchFor(LETTER_STEP[letter], pendingAlter()));
  };

  /** A drum chosen from the palette: written at the cursor in input mode. */
  const enterDrum = async (midi: number) => {
    if (!score()?.parts[cursor().part]?.percussion) return;
    if (!inputMode()) {
      setStatus("Activa la entrada de notas (N) para escribir la batería");
      return;
    }
    await enter(pitchFromMidi(midi));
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

  /** A note head dragged `steps` lines and spaces up (down if negative); the key signature gives its accidental. */
  const dragPitch = async (part: number, voice: number, m: number, start: number, index: number, steps: number) => {
    const s = score()!;
    const ev = voiceEvents(s.parts[part].measures[m], voice)?.find((e) => e.start === start);
    const drawn = voiceEvents(shown()!.parts[part].measures[m], voice)?.find((e) => e.start === start);
    if (ev?.kind !== "note" || drawn?.kind !== "note") return;
    const idx = diatonic(drawn.pitches[index]) + steps;
    const step = ((idx % 7) + 7) % 7;
    // like a click in note entry: what is on the staff is the written pitch, shifted under an octave line
    const written: Pitch = { step, alter: keyAlter(keyFifths(part, m), step), octave: Math.floor(idx / 7) + ottavaShiftAt(s.parts[part], m, start) };
    const to = toSounding(part, written, m);
    const from = pitchMidi(ev.pitches[index]);
    if (!(await run(api.editPitch(part, voice, m, start, from, { set: to })))) return;
    const c = { part, voice, m, start };
    setCursor(c);
    if (ev.pitches.length > 1) setChosen({ at: place(c), midi: pitchMidi(to) });
    setLastMidi(pitchMidi(to));
  };

  const toggleInputMode = () => {
    setInputMode(!inputMode());
  };
  /** The N key also explains the mode it just entered. */
  const toggleInputModeByKey = () => {
    setInputMode(!inputMode());
    setStatus(inputMode() ? "Modo entrada: A–G notas, Mayús+letra acorde, T ligadura, 0 silencio, 1–8 duración, . puntillo, + − alteraciones." : "Modo selección.");
  };

  // ---- note values -------------------------------------------------------------
  /** Outside note entry, choosing a value changes the selected note (rests are left alone). */
  const noteToChange = () => {
    const ev = cursorEvent();
    return !inputMode() && !many() && ev?.kind === "note" ? ev : null;
  };
  const changeValue = async (ticks: number) => {
    const c = cursor();
    await run(api.setDuration(c.part, c.voice, c.m, c.start, ticks));
  };
  const chooseDuration = async (d: number, entryOnly = false) => {
    setDur(d);
    while (!dotsFit(BASE[d], dots())) setDots(dots() - 1);
    if (!entryOnly && noteToChange()) {
      setDots(0);
      await changeValue(BASE[d]);
    }
  };
  const chooseDots = async (n: number, entryOnly = false) => {
    const note = entryOnly ? null : noteToChange();
    const written = note ? baseOf(notatedTicks(note)) : { base: BASE[dur()], dots: dots() };
    const next = written.dots === n ? 0 : n;
    if (!dotsFit(written.base, next)) {
      setStatus("Esa figura es demasiado corta para ese puntillo.");
      return;
    }
    setDots(next);
    if (!note) return;
    const key = Object.keys(BASE).map(Number).find((k) => BASE[k] === written.base);
    if (key) setDur(key);
    await changeValue(dottedTicks(written.base, next));
  };

  /** Change the pitch under the cursor (the chosen note, or all of them) and keep it chosen. */
  const editPitch = async (edit: PitchEdit) => {
    const c = cursor();
    const which = chosenPitch();
    const before = cursorEvent();
    if (!(await run(api.editPitch(c.part, c.voice, c.m, c.start, which, edit)))) return;
    const after = cursorEvent();
    if (before?.kind !== "note" || after?.kind !== "note") return;
    if (which !== null) {
      const old = new Set(before.pitches.map(pitchMidi));
      const now = after.pitches.map(pitchMidi).find((x) => !old.has(x));
      setChosen({ at: place(c), midi: now ?? which });
    }
    setLastMidi(pitchMidi(after.pitches[after.pitches.length - 1]));
  };
  /** An accidental changes the selected note; in note entry (or on a rest) it waits for the next one. */
  const toggleAlter = async (alter: number) => {
    const index = chosenGrace();
    const ev = cursorEvent();
    if (index !== null && ev?.kind === "note") {
      const c = cursor();
      const written = ev.grace![index].pitches.map((p) => writtenPitch(p, readAt(c.part, c.m)));
      const same = written.every((p) => p.alter === alter);
      await editGrace({ alter: same ? keyAlter(keyFifths(c.part, c.m), written[0].step) : alter });
      return;
    }
    const note = noteToChange();
    if (!note) {
      setPendingAlter(pendingAlter() === alter ? null : alter);
      return;
    }
    const c = cursor();
    const which = chosenPitch();
    const written = note.pitches.filter((p) => which === null || pitchMidi(p) === which).map((p) => writtenPitch(p, readAt(c.part, c.m)));
    // asking again for the accidental it has goes back to the key signature
    const same = written.every((p) => p.alter === alter);
    await editPitch({ alter: same ? keyAlter(keyFifths(c.part, c.m), written[0].step) : alter });
  };
  const enharmonic = async () => {
    if (chosenGrace() !== null) await editGrace("enharmonic");
    else if (!many() && cursorEvent()?.kind === "note") await editPitch("enharmonic");
  };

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
      const cand = toSounding(t.part, { step, alter, octave: o }, t.m);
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

  const deleteSelected = async () => {
    if (await deleteMark()) return true;
    const index = chosenGrace();
    if (index !== null) {
      const c = cursor();
      if (await run(api.removeGrace(c.part, c.voice, c.m, c.start, index))) setGrace(null);
      return true;
    }
    const one = chosenPitch();
    if (one !== null) {
      const c = cursor();
      if (await run(api.removePitch(c.part, c.voice, c.m, c.start, one))) setChosen(null);
      return true;
    }
    const sel = many();
    if (!sel) return false;
    if (await run(api.deleteEvents(sel.refs))) setPicked([]);
    return true;
  };
  const deleteAtCursor = async () => {
    if (!(await deleteSelected())) await run(api.deleteEvent(cursor().part, cursor().voice, cursor().m, cursor().start));
  };
  const deleteBackwards = async () => {
    if (await deleteSelected()) return;
    await run(api.deleteEvent(cursor().part, cursor().voice, cursor().m, cursor().start));
    move(-1);
  };

  // ---- expression marks, repeats and jumps ---------------------------------
  const spannerStatus = (kind: SpannerKind) =>
    setStatus(
      kind === "slur" ? "Ligadura de expresión (S de nuevo la quita)"
      : kind === "crescendo" ? "Crescendo (< de nuevo lo quita)"
      : kind === "decrescendo" ? "Decrescendo (> de nuevo lo quita)"
      : kind === "pedal" ? "Pedal (púlsalo otra vez sobre lo mismo para quitarlo)"
      : kind === "trill" ? "Trino (suena alternando con la nota superior)"
      : kind === "ritardando" || kind === "accelerando" ? "Cambio gradual de tempo (púlsalo otra vez sobre lo mismo para quitarlo)"
      : "Octava (púlsala otra vez sobre lo mismo para quitarla): las notas suenan desplazadas",
    );
  /** Time span of a spanner from one event to another: slurs end on the last note, the rest after it. */
  const spanTo = (kind: SpannerKind, first: EventRef, last: EventRef) => {
    const s = score()!;
    const e = findEvent(s, last)!;
    const tick = kind === "slur" ? e.start : Math.min(e.start + e.ticks, measureLen(s, last.measure));
    return { start: { measure: first.measure, tick: first.start }, end: { measure: last.measure, tick } };
  };
  const addSpanner = async (kind: SpannerKind) => {
    const sel = many();
    if (sel && sel.lanes.size > 1) {
      // one per instrument, over its selected notes
      const list = mainLanes(score()!, sel.refs)
        .filter((l) => kind !== "slur" || refKey(l.first) !== refKey(l.last))
        .map((l) => ({ part: l.part, spanner: { kind, voice: l.voice, ...spanTo(kind, l.first, l.last) } }));
      if (!list.length) setStatus("La selección no tiene notas suficientes para eso.");
      else if (await run(api.toggleSpanners(list))) spannerStatus(kind);
      return;
    }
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
    if (await run(api.toggleSpanner(r.part, kind, r.voice, start, end))) spannerStatus(kind);
  };
  /** Dynamic marking at the cursor event; pressing the same one again removes it. */
  const setDynamic = async (name: string) => {
    const sel = many();
    if (sel && new Set(sel.refs.map((r) => r.part)).size > 1) {
      // over several instruments each one gets it where its selection starts
      await run(api.setDynamicEvents(firstOfParts(score()!, sel.refs), name));
      return;
    }
    const c = cursor();
    await run(api.setDynamic(c.part, c.voice, c.m, c.start, name));
  };
  /** Articulation on every note of the selection (or the cursor note). */
  const toggleArtic = async (kind: ArticKind) => {
    const sel = many();
    if (sel) {
      await run(api.toggleArticulationEvents(sel.refs, kind));
      return;
    }
    const r = currentRange();
    await run(api.toggleArticulation(r.part, r.voice, { measure: r.from.m, tick: r.from.start }, { measure: r.to.m, tick: r.to.start }, kind));
  };
  /** Fermata or breath mark on every note and rest of the selection (or the cursor one). */
  const toggleHold = async (kind: HoldKind) => {
    await run(api.toggleHold(many()?.refs ?? [toRef(cursor())], kind));
  };
  /** Stem direction of the selected notes; "flip" turns the one at the cursor around. */
  const setStem = async (dir: StemDir | "flip" | null, drawnUp?: boolean) => {
    const e = cursorEvent();
    const next = dir === "flip" ? ((e?.stem ? e.stem === "up" : drawnUp) ? "down" : "up") : dir;
    if (!(await run(api.setStem(many()?.refs ?? [toRef(cursor())], next)))) setStatus("La dirección de la plica se elige sobre notas.");
  };
  /** Write the selected notes on the staff above or below of their instrument. */
  const moveStaff = async (up: boolean) => {
    await run(api.moveToStaff(many()?.refs ?? [toRef(cursor())], up));
  };
  const setBeam = async (mode: BeamMode | null) => {
    if (!(await run(api.setBeam(many()?.refs ?? [toRef(cursor())], mode)))) setStatus("Las vigas se eligen sobre notas.");
  };
  /** Arpeggio, tremolo or glissando on the selected notes (a two-note tremolo, on the first one). */
  const toggleEffect = async (kind: EffectKind) => {
    if (await run(api.toggleEffect(many()?.refs ?? [toRef(cursor())], kind))) return;
    setStatus(
      kind.startsWith("arpeggio") ? "El arpegio necesita un acorde (dos notas o más)."
        : kind.startsWith("pair") ? "El trémolo entre dos notas necesita dos notas seguidas de la misma figura en el compás: elige la primera."
          : "Elige primero una nota.",
    );
  };
  /** Guitar technique on the selected notes (the same one again takes it away). */
  const toggleGuitar = async (kind: GuitarKind) => {
    await run(api.toggleGuitar(many()?.refs ?? [toRef(cursor())], kind));
  };
  /** First (mask 1) or second (mask 2) ending over the measures of the selection. */
  const addVolta = async (mask: number) => {
    const measures = selection()?.refs.map((r) => r.measure) ?? [cursor().m];
    const last = Math.max(...measures);
    const end = { measure: last, tick: measureLen(score()!, last) };
    if (await run(api.toggleSpanner(0, "volta", 0, { measure: Math.min(...measures), tick: 0 }, end, mask))) {
      setStatus("Casilla creada: añade la repetición «:|» al final de la primera casilla. Púlsala otra vez para quitarla.");
    }
  };
  const toggleRepeat = (start: boolean) => run(api.toggleRepeat(cursor().m, start));
  const toggleMarker = (marker: Marker) => run(api.toggleMarker(cursor().m, marker));
  const setJump = (jump: Jump) => run(api.setJump(cursor().m, jump));
  const removeSpanners = async () => {
    const sel = many();
    if (sel) {
      await run(api.removeSpannersSpans(lanesOf(sel.refs).map((l) => ({ part: l.part, voice: l.voice, from: spanTo("pedal", l.first, l.last).start, to: spanTo("pedal", l.first, l.last).end }))));
      return;
    }
    const r = currentRange();
    const toEv = voiceEvents(score()!.parts[r.part].measures[r.to.m], r.voice)?.find((e) => e.start === r.to.start);
    const end = { measure: r.to.m, tick: (toEv?.start ?? r.to.start) + (toEv?.ticks ?? 0) };
    await run(api.removeSpanners(r.part, r.voice, { measure: r.from.m, tick: r.from.start }, end));
  };

  // ---- clipboard -------------------------------------------------------------
  /** The selection, or the event under the cursor. */
  const selectedRefs = (): EventRef[] => selection()?.refs ?? (cursorEvent() ? [toRef(cursor())] : []);
  const copy = async () => {
    try {
      await api.copyEvents(selectedRefs());
      setStatus("Copiado (Ctrl+V pega en la posición del cursor).");
    } catch (e) {
      setStatus(String(e));
    }
  };
  const cut = async () => {
    if (await run(api.cutEvents(selectedRefs()))) {
      clearSelection();
      setStatus("Cortado (Ctrl+V pega en la posición del cursor).");
    }
  };
  /** Show what was pasted selected, so that it can be moved on or repeated again. */
  const showPasted = async (p: Promise<Pasted>) => {
    try {
      const { score: next, first, last } = await p;
      batch(() => {
        clearSelection();
        apply(next);
        const several = refKey(first) !== refKey(last);
        if (several) {
          setAllVoices(first.part !== last.part || first.voice !== last.voice);
          setAnchor(cursorAt(first));
        }
        setCursorRaw(cursorAt(several ? last : first));
      });
    } catch (e) {
      setStatus(String(e));
    }
  };
  /** Paste where the selection starts, or at the cursor. */
  const paste = () => {
    const refs = selection()?.refs;
    const at = refs ? refs.reduce((a, b) => (b.part < a.part || (b.part === a.part && (b.measure < a.measure || (b.measure === a.measure && b.start < a.start))) ? b : a)) : toRef(cursor());
    return showPasted(api.pasteEvents(at.part, at.voice, at.measure, at.start));
  };
  const repeatSelection = () => showPasted(api.repeatEvents(selectedRefs()));

  // ---- measures --------------------------------------------------------------
  /** First and last measure of the selection, or the one under the cursor. */
  const measureRange = (): [number, number] => {
    const ms = selection()?.refs.map((r) => r.measure) ?? [cursor().m];
    return [ms.reduce((a, b) => Math.min(a, b)), ms.reduce((a, b) => Math.max(a, b))];
  };
  /** One empty measure before or after the selection; the cursor goes to it. */
  const insertMeasure = async (after: boolean) => {
    const [first, last] = measureRange();
    const at = after ? last + 1 : first;
    const c = cursor();
    clearSelection();
    if (await run(api.insertMeasures(at, 1))) setCursor({ ...c, m: at, start: 0 });
  };
  const deleteMeasures = async () => {
    const [first, last] = measureRange();
    const count = Math.max(...score()!.parts.map((p) => p.measures.length));
    if (last - first + 1 >= count) {
      setStatus("La partitura necesita al menos un compás.");
      return;
    }
    const c = cursor();
    // the selection points at measures that are about to go
    clearSelection();
    if (!(await run(api.deleteMeasures(first, last)))) return;
    setCursor({ ...c, m: Math.min(first, score()!.parts[c.part].measures.length - 1), start: 0 });
    setStatus(`${last > first ? `${last - first + 1} compases eliminados` : "Compás eliminado"} (Ctrl+Z lo deshace).`);
  };

  // ---- voices, tuplets, transposition ---------------------------------------
  /** Switch the active voice (0-3), keeping the cursor on the same beat when possible. */
  const setVoice = (v: number) => {
    const c = cursor();
    const evs = voiceEvents(score()!.parts[c.part].measures[c.m], v);
    const ev = evs?.find((e) => e.start <= c.start && c.start < e.start + e.ticks) ?? evs?.[0];
    // choosing the voice already active keeps the selection
    (v === c.voice ? setCursorRaw : setCursor)({ ...c, voice: v, start: ev ? ev.start : 0 });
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
        setDots(0);
      }
      setStatus(`Tuplet ${actual}:${normal} — escribe las notas de cada hueco (o Ctrl+0 para quitarlo)`);
    }
  };
  const clearTuplet = async () => {
    const c = cursor();
    await run(api.clearTuplet(c.part, c.voice, c.m, c.start));
  };

  const transpose = async (semi: number) => {
    const sel = many();
    if (sel) {
      await run(api.transposeEvents(sel.refs, semi));
      return;
    }
    const c = cursor();
    if (cursorEvent()?.kind !== "note") return;
    if (chosenGrace() !== null) {
      await editGrace({ move: semi });
      return;
    }
    if (chosenPitch() !== null) {
      await editPitch({ move: semi });
      return;
    }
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
      setStatus(`Transpuesto ${semi > 0 ? "+" : ""}${semi} semitono${Math.abs(semi) > 1 ? "s" : ""} ${from === 0 ? "en toda la pieza" : `desde el compás ${measureNumber(score()!, from) ?? 0}`}: armadura y cifrado incluidos (tonalidad final ${KEY_NAMES[f + 7] ?? f}). Ctrl+Z lo deshace.`);
    }
  };

  // ---- mouse -----------------------------------------------------------------
  const onPick = async (part: number, voice: number, m: number, start: number, pos: number | null, extend = false, toggle = false) => {
    const c = cursor();
    if (extend) {
      setPicked([]);
      setMark(null);
      if (!anchor()) setAnchor(c);
      setCursorRaw({ part, voice, m, start });
      // inside one voice the status bar stays as it was
      if (allVoices() || anchor()!.part !== part || anchor()!.voice !== voice) announce();
      return;
    }
    if (toggle) {
      togglePicked({ part, voice, measure: m, start });
      return;
    }
    setCursor({ part, voice, m, start });
    if (!inputMode() && pos !== null) {
      const midi = pitchAtPos({ part, voice, m, start }, pos);
      if (midi !== null) choosePitch(midi);
    }
    if (inputMode() && pos !== null) {
      const s = score()!;
      if (s.parts[part].percussion) {
        await enter(pitchFromMidi(drumFromPos(pos)));
        return;
      }
      const bottom = bottomLineIndex(clefAt(s.parts[part], m, start));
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
    clearSelection();
    const evs = voiceEvents(score()!.parts[part].measures[c.m], c.voice);
    const ev = evs ? (evs.find((e) => e.start <= c.start && c.start < e.start + e.ticks) ?? evs[0]) : null;
    setCursor({ ...c, part, start: ev ? ev.start : 0 });
  };
  const addInstrument = async () => {
    const ins = INSTRUMENTS[newInstrument()];
    if (await run(api.addPart(ins.name, stavesOf(ins), ins.program, ins.percussion ?? false, ins.transpose, ins.tuning))) selectPart(score()!.parts.length - stavesOf(ins).length);
  };

  return {
    score, cursor, setCursor, dur, setDur, dots, chooseDuration, chooseDots, pendingAlter, setPendingAlter, inputMode, setInputMode,
    setLastMidi, status, setStatus, dirty, setDirty, newInstrument, setNewInstrument, transposeScope, setTransposeScope,
    shown, viewed, partMode, viewStaves, showPart: (part: number | null) => batch(() => { setPartMode(part !== null); if (part !== null && !viewStaves()?.includes(part)) selectPart(part); }), viewPart, setPartLayout, layout, ticks, selection, mark, clearSelection, selectMeasure, selectAll, extendStaff, extendToEnd, selectMark, deleteMark, adjust, adjustMark, setFrame, insertFrame, apply, run, goToStart, cursorEvent, positions, move, moveWithSelection,
    enterSounding, enterLetter, enterDrum, enterMidi, dragPitch, enterRest, toggleInputMode, toggleInputModeByKey, toggleAlter, enharmonic, chosenPitch, chosenIndex, stepInChord, targetNote, addToChord, toggleTie,
    deleteAtCursor, deleteBackwards, addSpanner, setDynamic, toggleArtic, pageView, setPageView, toggleHold, toggleEffect, toggleGuitar, moveStaff, setStem, setBeam, addGrace, toggleGraceSlur, chooseGrace, chosenGrace, stepGrace, addVolta, toggleRepeat, toggleMarker, setJump, removeSpanners,
    copy, cut, paste, repeatSelection, insertMeasure, deleteMeasures, setVoice, makeTuplet, clearTuplet, transpose, transposeRange, onPick, cycleString, selectPart, addInstrument,
  };
}

export type Editor = ReturnType<typeof createEditor>;
