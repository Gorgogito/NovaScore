/** What is selected: which events a pair of cursors or a Ctrl+click list covers. Pure functions, tested with `npm test`. */
import type { Cursor, EventData, Score, Spanner } from "./types";

export interface EventRef {
  part: number;
  voice: number;
  measure: number;
  start: number;
}

/** A single mark picked with the mouse, to delete it. */
export type Mark =
  | { type: "spanner"; part: number; spanner: Spanner }
  | { type: "dynamic" | "text" | "system" | "expression"; ref: EventRef }
  | { type: "rehearsal"; measure: number }
  | { type: "frame"; measure: number };

export interface Selection {
  /** The selected events, in time order inside each part and voice. */
  refs: EventRef[];
  keys: Set<string>;
  /** "part:voice" of every voice with something selected. */
  lanes: Set<string>;
}

export const VOICES = 4;
export const refKey = (r: EventRef) => `${r.part}:${r.voice}:${r.measure}:${r.start}`;
export const toRef = (c: Cursor): EventRef => ({ part: c.part, voice: c.voice, measure: c.m, start: c.start });

/** Events of a voice in a measure (none when the voice has no content there). */
export const eventsOf = (s: Score, part: number, voice: number, m: number): EventData[] => {
  const measure = s.parts[part]?.measures[m];
  if (!measure) return [];
  return voice === 0 ? measure.events : (measure.voices?.[voice - 1] ?? []);
};

export const findEvent = (s: Score, r: EventRef) => eventsOf(s, r.part, r.voice, r.measure).find((e) => e.start === r.start);

/** Position as one comparable number. */
const at = (measure: number, tick: number) => measure * 1_000_000 + tick;

export const makeSelection = (refs: EventRef[]): Selection | null =>
  refs.length ? { refs, keys: new Set(refs.map(refKey)), lanes: new Set(refs.map((r) => `${r.part}:${r.voice}`)) } : null;

/**
 * The range between two cursors. Inside one voice (and unless `allVoices`) it covers that voice from one to the other;
 * otherwise it covers every voice of every part in between, over the time the two ends span.
 */
export function rangeRefs(s: Score, a: Cursor, b: Cursor, allVoices: boolean): EventRef[] {
  if (a.part >= s.parts.length || b.part >= s.parts.length) return [];
  const oneVoice = !allVoices && a.part === b.part && a.voice === b.voice;
  const startOf = (c: Cursor) => at(c.m, c.start);
  const from = Math.min(startOf(a), startOf(b));
  const last = Math.max(startOf(a), startOf(b));
  // time where the range ends: the end of whichever endpoint finishes later
  const endOf = (c: Cursor) => {
    const e = eventsOf(s, c.part, c.voice, c.m).find((x) => x.start <= c.start && c.start < x.start + x.ticks);
    return at(c.m, e ? e.start + e.ticks : c.start + 1);
  };
  const end = Math.max(endOf(a), endOf(b));
  const refs: EventRef[] = [];
  const parts = [Math.min(a.part, b.part), Math.max(a.part, b.part)];
  for (let part = parts[0]; part <= parts[1]; part++) {
    for (let voice = 0; voice < VOICES; voice++) {
      if (oneVoice && voice !== a.voice) continue;
      for (let measure = Math.floor(from / 1_000_000); measure <= Math.floor(last / 1_000_000) && measure < s.parts[part].measures.length; measure++) {
        for (const e of eventsOf(s, part, voice, measure)) {
          const t = at(measure, e.start);
          if (t >= from && (oneVoice ? t <= last : t < end)) refs.push({ part, voice, measure, start: e.start });
        }
      }
    }
  }
  return refs;
}

/** A Ctrl+click list without the events that no longer exist. */
export const existingRefs = (s: Score, refs: EventRef[]) => refs.filter((r) => findEvent(s, r));

export const sortRefs = (refs: EventRef[]) =>
  [...refs].sort((a, b) => a.part - b.part || a.voice - b.voice || at(a.measure, a.start) - at(b.measure, b.start));

/** First and last selected event of every part and voice, in time. */
export function lanesOf(refs: EventRef[]): { part: number; voice: number; first: EventRef; last: EventRef }[] {
  const lanes = new Map<string, { part: number; voice: number; first: EventRef; last: EventRef }>();
  for (const r of sortRefs(refs)) {
    const lane = lanes.get(`${r.part}:${r.voice}`);
    if (lane) lane.last = r;
    else lanes.set(`${r.part}:${r.voice}`, { part: r.part, voice: r.voice, first: r, last: r });
  }
  return [...lanes.values()];
}

/** The voice of each part that a slur or hairpin over the selection goes to: the first one with notes. */
export function mainLanes(s: Score, refs: EventRef[]) {
  const withNotes = refs.filter((r) => findEvent(s, r)?.kind === "note");
  const lanes = lanesOf(withNotes);
  return lanes.filter((l, i) => lanes.findIndex((o) => o.part === l.part) === i);
}

/** The earliest selected event of each part. */
export function firstOfParts(s: Score, refs: EventRef[]): EventRef[] {
  const first = new Map<number, EventRef>();
  const notes = refs.filter((r) => findEvent(s, r)?.kind === "note");
  for (const r of notes.length ? notes : refs) {
    const f = first.get(r.part);
    if (!f || at(r.measure, r.start) < at(f.measure, f.start) || (r.measure === f.measure && r.start === f.start && r.voice < f.voice)) first.set(r.part, r);
  }
  return [...first.values()];
}
