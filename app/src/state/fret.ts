/** Entrada por traste (F2) y técnicas de guitarra. */
import { createSignal } from "solid-js";
import { api } from "../api";
import { pitchFromMidi } from "../constants";
import { MAX_FRET } from "../tab";
import { Tech, voiceEvents } from "../types";
import type { Editor } from "./editor";

export function createFret(ed: Editor) {
  const { score, cursor, setCursor, dur, setDur, setStatus, run } = ed;
  const [fretMode, setFretMode] = createSignal(false);
  /** Cuerda activa (1 = la más aguda). */
  const [fretString, setFretString] = createSignal(1);
  let lastFret: { part: number; voice: number; m: number; start: number; string: number; fret: number; t: number } | null = null;

  const tuning = () => score()?.parts[cursor().part]?.tuning ?? null;

  const toggle = () => {
    if (fretMode()) {
      setFretMode(false);
      setStatus("Entrada por traste desactivada.");
      return;
    }
    const t = tuning();
    if (!t) {
      setStatus("Entrada por traste: elige antes «Tablatura» en el selector del instrumento.");
      return;
    }
    setFretMode(true);
    ed.setInputMode(true);
    setFretString(Math.min(fretString(), t.length));
    setStatus(`Entrada por traste: ↑↓ cuerda (${fretString()}), 0–9 traste (dos cifras seguidas = traste de dos cifras), [ ] duración, R silencio, F2 sale.`);
  };

  /** Digit typed in fret mode: writes the note at the active string, or extends the last fret to two digits. */
  const typeFret = async (digit: number) => {
    const t = tuning();
    if (!t) return;
    const n = t.length;
    const c = cursor();
    const now = Date.now();
    const last = lastFret;
    // second digit of a two-digit fret: change the note just written
    if (last && last.part === c.part && last.voice === c.voice && now - last.t < 900 && last.fret * 10 + digit <= MAX_FRET && last.fret >= 1) {
      const fret = last.fret * 10 + digit;
      if (await run(api.transpose(last.part, last.voice, last.m, last.start, fret - last.fret))) {
        await run(api.setString(last.part, last.voice, last.m, last.start, t[n - last.string] + fret, last.string));
        lastFret = { ...last, fret, t: now };
        setCursor({ ...c });
        setStatus(`Cuerda ${last.string}, traste ${fret}`);
      }
      return;
    }
    const string = fretString();
    const midi = t[n - string] + digit;
    const start = c.start;
    const m = c.m;
    if (await ed.enterSounding(pitchFromMidi(midi))) {
      await run(api.setString(c.part, c.voice, m, start, midi, string), false);
      lastFret = { part: c.part, voice: c.voice, m, start, string, fret: digit, t: now };
      setStatus(`Cuerda ${string}, traste ${digit}`);
    }
  };

  /** Keys that mean something else in fret mode; `true` when the key was used here. */
  const handleKey = async (key: string): Promise<boolean> => {
    const k = key.toLowerCase();
    const t = tuning();
    if (!fretMode() || !t) return false;
    if (k >= "0" && k <= "9" && k.length === 1) {
      await typeFret(Number(k));
    } else if (k === "arrowup" || k === "arrowdown") {
      setFretString(Math.max(1, Math.min(t.length, fretString() + (k === "arrowup" ? -1 : 1))));
      lastFret = null;
      setStatus(`Cuerda ${fretString()}`);
    } else if (k === "[") {
      setDur(Math.max(1, dur() - 1));
    } else if (k === "]") {
      setDur(Math.min(8, dur() + 1));
    } else if (k === "r") {
      lastFret = null;
      await ed.enterRest();
    } else {
      // moving or deleting ends a two-digit fret, but those keys keep their usual meaning
      if (k === "arrowleft" || k === "arrowright" || k === "backspace" || k === "delete") lastFret = null;
      return false;
    }
    return true;
  };

  const currentTech = (): Tech | undefined => {
    const t = ed.targetNote();
    return t ? voiceEvents(score()!.parts[t.part].measures[t.m], t.voice)?.find((x) => x.start === t.start)?.tech : undefined;
  };
  /** Guitar technique on the note under the cursor (the same one again removes it). */
  const setTech = async (tech: Tech | null) => {
    const t = ed.targetNote();
    if (!t) {
      setStatus("Elige primero una nota de la tablatura.");
      return;
    }
    await run(api.setTech(t.part, t.voice, t.m, t.start, tech));
  };

  return { fretMode, fretString, tuning, toggle, handleKey, currentTech, setTech };
}

export type Fret = ReturnType<typeof createFret>;
