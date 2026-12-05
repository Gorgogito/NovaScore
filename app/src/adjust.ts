// Manual changes to how something is drawn (see `nova-core/src/adjust.rs`): what the interface needs to read them and
// to say which element to change. Distances are layout units, which are tenths of a staff space.
import type { EventRef, Mark } from "./selection";
import type { Adjust, AdjustTarget, EventData, Score, SpPos, Spanner, SpannerKind } from "./types";

/** Colour of hidden elements on screen (they are not printed at all). */
export const HIDDEN_INK = "#bdbdb4";

export const hexColor = (c: [number, number, number]) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
export const rgbColor = (hex: string): [number, number, number] => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as [number, number, number];

export const adjustOf = (ev: EventData | undefined, of: AdjustTarget): Adjust => ev?.adjust?.find((a) => a.of === of) ?? {};

/** How an element is drawn: moved by `dx`, `dy`, in `ink`. `usual` is its colour when nothing was changed. */
export function look(a: Adjust | undefined, print: boolean, usual = "var(--ink)") {
  return { dx: a?.x ?? 0, dy: a?.y ?? 0, ink: a?.hidden ? (print ? "none" : HIDDEN_INK) : a?.color ? hexColor(a.color) : usual };
}

/** Two picks of the same element, whatever changed in how it is drawn. */
export function sameMark(a: Mark | null | undefined, b: Mark): boolean {
  if (!a || a.type !== b.type) return false;
  if (a.type === "spanner" && b.type === "spanner") {
    const key = (s: Spanner) => `${s.kind}:${s.voice}:${s.start.measure}:${s.start.tick}:${s.end.measure}:${s.end.tick}`;
    return a.part === b.part && key(a.spanner) === key(b.spanner);
  }
  if ((a.type === "rehearsal" || a.type === "frame") && (b.type === "rehearsal" || b.type === "frame")) return a.type === b.type && a.measure === b.measure;
  if ("ref" in a && "ref" in b) return a.ref.part === b.ref.part && a.ref.voice === b.ref.voice && a.ref.measure === b.ref.measure && a.ref.start === b.ref.start;
  return false;
}

/** Something that can be adjusted, as the core names it. */
export type Item =
  | { type: "event"; at: EventRef; of: AdjustTarget }
  | { type: "spanner"; part: number; kind: SpannerKind; voice: number; start: SpPos; end: SpPos }
  | { type: "rehearsal"; measure: number };

/** What the core calls the element of a mark. */
export function itemOf(m: Exclude<Mark, { type: "frame" }>): Item {
  if (m.type === "spanner") return { type: "spanner" as const, part: m.part, kind: m.spanner.kind, voice: m.spanner.voice, start: m.spanner.start, end: m.spanner.end };
  if (m.type === "rehearsal") return { type: "rehearsal" as const, measure: m.measure };
  return { type: "event" as const, at: m.ref, of: m.type };
}

/** The mark as it is in this score now (`null` if it is gone). */
export function refreshMark(score: Score, m: Mark): Mark | null {
  if (m.type === "frame") return score.parts[0]?.measures[m.measure]?.frame ? m : null;
  if (m.type === "spanner") {
    const spanner = score.parts[m.part]?.spanners?.find((s) => sameMark(m, { type: "spanner", part: m.part, spanner: s }));
    return spanner ? { type: "spanner", part: m.part, spanner } : null;
  }
  return m;
}

export function adjustOfMark(score: Score, m: Mark): Adjust {
  if (m.type === "spanner") {
    const now = refreshMark(score, m);
    return (now?.type === "spanner" && now.spanner.adjust) || {};
  }
  if (m.type === "rehearsal") return score.parts[0]?.measures[m.measure]?.rehearsal_adjust ?? {};
  // frames have their own properties
  if (m.type === "frame") return {};
  const measure = score.parts[m.ref.part]?.measures[m.ref.measure];
  const events = m.ref.voice === 0 ? measure?.events : measure?.voices?.[m.ref.voice - 1];
  return adjustOf(events?.find((e) => e.start === m.ref.start), m.type);
}
