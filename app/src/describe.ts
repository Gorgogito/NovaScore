/** A sentence for a screen reader: where the cursor is and what is there. Pure, so Node can test it. */
import { measureNumber, type EventData, type Score } from "./types.ts";

const STEPS = ["do", "re", "mi", "fa", "sol", "la", "si"];
const ALTER: Record<string, string> = { "-2": " doble bemol", "-1": " bemol", "1": " sostenido", "2": " doble sostenido" };
const NAMES: [number, string][] = [[1920 * 2, "cuadrada"], [1920, "redonda"], [960, "blanca"], [480, "negra"], [240, "corchea"], [120, "semicorchea"], [60, "fusa"], [30, "semifusa"]];

function lengthName(ticks: number): string {
  for (const [t, n] of NAMES) {
    if (ticks === t) return n;
    if (ticks === t * 1.5) return `${n} con puntillo`;
    if (ticks === t * 1.75) return `${n} con doble puntillo`;
  }
  return `${ticks} ticks`;
}

/** «do sostenido 4, negra». */
export function describeEvent(e: EventData): string {
  const dur = lengthName(e.ticks);
  if (e.kind === "rest") return `silencio de ${dur}`;
  const notes = [...e.pitches].sort((a, b) => a.octave * 7 + a.step - (b.octave * 7 + b.step)).map((p) => `${STEPS[p.step]}${ALTER[String(p.alter)] ?? ""} ${p.octave}`);
  const what = notes.length > 1 ? `acorde de ${notes.length} notas: ${notes.join(", ")}` : notes[0];
  return `${what}, ${dur}${e.tie ? ", ligada a la siguiente" : ""}`;
}

/** «Compás 3, tiempo 2, voz 1, Piano: do 4, negra». */
export function describeCursor(score: Score, c: { part: number; voice: number; m: number; start: number }): string {
  const part = score.parts[c.part];
  const m = part?.measures[c.m];
  if (!m) return "";
  const number = measureNumber(score, c.m);
  const lane = c.voice === 0 ? m.events : m.voices?.[c.voice - 1] ?? [];
  const at = lane.find((e) => e.start === c.start);
  const beat = c.start / 480 + 1;
  const where = `${number === null ? "Anacrusa" : `Compás ${number}`}, tiempo ${Number.isInteger(beat) ? beat : beat.toFixed(2)}, voz ${c.voice + 1}, ${part.name}`;
  return at ? `${where}: ${describeEvent(at)}` : `${where}: vacío`;
}
