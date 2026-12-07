// Where the beams of a measure go: used to draw them and to know the room they take.
import { baseOf, LBeam, LEvent, LLane, SP, staffIdx, STAFF_H } from "./layout";
import { notatedTicks } from "./types";

export const BEAM_T = 5;
export const HEAD_W = 11.8;

export const flagsOf = (base: number) => (base <= 240 ? Math.min(4, Math.round(Math.log2(480 / base))) : 0);

export interface BeamGeo {
  tips: Map<number, number>; // event index -> stem tip y
  lines: { x1: number; y1: number; x2: number; y2: number }[];
}

/** The lane as it is drawn when some of its notes are written on another staff: how far each one is from its own, and
 *  which way the stems of a beam shared by two staves go. `tops` are the staves of the system. */
export function crossLane(lane: LLane, tops: number[]): LLane {
  if (!lane.events.some((e) => e.cross)) return lane;
  const events = lane.events.map((le) => (le.cross ? { ...le, dy: tops[lane.part + le.cross] - tops[lane.part] } : le));
  const beams = lane.beams.map((b) => {
    const group = events.slice(b.from, b.to + 1).filter((e) => e.ev.kind === "note");
    const high = Math.min(...group.map((e) => e.dy ?? 0));
    if (group.every((e) => (e.dy ?? 0) === high)) return b;
    // from the upper staff the stems go down to the beam, from the lower one up
    for (let k = b.from; k <= b.to; k++) events[k] = { ...events[k], stemUp: (events[k].dy ?? 0) > high };
    return { ...b, knee: true };
  });
  return { ...lane, events, beams };
}

/** Compute beam lines and stem tips for the groups of one staff in one measure. */
/** Mensural notation has no beams: every short note keeps its own flag. */
export function computeBeams(lane: LLane, top: number, percussion: boolean, mensural = false): BeamGeo {
  const evs = lane.events;
  const bottomY = top + STAFF_H;
  const geo: BeamGeo = { tips: new Map(), lines: [] };
  if (mensural) return geo;
  const yOf = (idx: number, bottomIdx: number) => bottomY - (idx - bottomIdx) * (SP / 2);
  const stemX = (le: LEvent, up: boolean) => (up ? le.x + HEAD_W - 0.6 : le.x + 0.6);

  /** A beam between two staves: level, halfway between the notes above it and those below. */
  const kneeBeam = (idxs: number[]) => {
    const heads = (k: number) => {
      const ev = evs[k].ev;
      return ev.kind === "note" ? ev.pitches.map((p) => yOf(staffIdx(percussion, p), evs[k].bottom) + (evs[k].dy ?? 0)) : [];
    };
    const above = idxs.filter((k) => !evs[k].stemUp).flatMap(heads);
    const below = idxs.filter((k) => evs[k].stemUp).flatMap(heads);
    const y = (Math.max(...above) + Math.min(...below)) / 2;
    const xs = idxs.map((k) => stemX(evs[k], evs[k].stemUp));
    const flags = idxs.map((k) => flagsOf(baseOf(notatedTicks(evs[k].ev)).base));
    // the other beams hang under the first, so the stems that come from above reach the last of theirs
    idxs.forEach((k, i) => geo.tips.set(k, evs[k].stemUp ? y : y + (flags[i] - 1) * 1.5 * BEAM_T));
    for (let lv = 0; lv < Math.max(...flags); lv++) {
      const at = y + lv * 1.5 * BEAM_T;
      for (let i = 0; i < idxs.length; i++) {
        if (flags[i] <= lv) continue;
        let j = i;
        while (j + 1 < idxs.length && flags[j + 1] > lv) j++;
        const [xa, xb] = i !== j ? [xs[i], xs[j]] : i < idxs.length - 1 ? [xs[i], xs[i] + 7] : [xs[i] - 7, xs[i]];
        geo.lines.push({ x1: xa - 0.6, y1: at, x2: xb + 0.6, y2: at });
        i = j;
      }
    }
  };

  lane.beams.forEach((b: LBeam) => {
    const idxs: number[] = [];
    for (let k = b.from; k <= b.to; k++) idxs.push(k);
    const up = b.stemUp;
    const dir = up ? -1 : 1;
    const anchor = (k: number) => {
      const ev = evs[k].ev;
      if (ev.kind !== "note") return 0;
      const ids = ev.pitches.map((p) => staffIdx(percussion, p));
      return yOf(up ? Math.max(...ids) : Math.min(...ids), evs[k].bottom) + (evs[k].dy ?? 0);
    };
    if (b.knee) return kneeBeam(idxs);
    const xs = idxs.map((k) => stemX(evs[k], up));
    const x1 = xs[0];
    const x2 = xs[xs.length - 1];
    let y1 = anchor(idxs[0]) + dir * 3.5 * SP;
    let y2 = anchor(idxs[idxs.length - 1]) + dir * 3.5 * SP;
    y2 = y1 + Math.max(-1.5 * SP, Math.min(1.5 * SP, y2 - y1));
    const lineY = (x: number) => (x2 === x1 ? y1 : y1 + ((y2 - y1) * (x - x1)) / (x2 - x1));
    // Every stem keeps a minimum length of 2.5 staff spaces.
    let shift = 0;
    idxs.forEach((k, i) => {
      const need = anchor(k) + dir * 2.5 * SP;
      shift = Math.max(shift, up ? lineY(xs[i]) - need : need - lineY(xs[i]));
    });
    y1 += dir * shift;
    y2 += dir * shift;
    idxs.forEach((k, i) => geo.tips.set(k, lineY(xs[i])));

    // Beam levels: 0 = primary, 1.. = secondary (16th, 32nd, 64th).
    const flags = idxs.map((k) => flagsOf(baseOf(notatedTicks(evs[k].ev)).base));
    const maxLevel = Math.max(...flags);
    const thick = up ? BEAM_T / 2 : -BEAM_T / 2;
    for (let lv = 0; lv < maxLevel; lv++) {
      const off = -dir * lv * 1.5 * BEAM_T; // secondary beams sit toward the noteheads
      let i = 0;
      while (i < idxs.length) {
        if (flags[i] <= lv) {
          i++;
          continue;
        }
        let j = i;
        while (j + 1 < idxs.length && flags[j + 1] > lv) j++;
        let xa = xs[i];
        let xb = xs[j];
        if (i === j) {
          // Stub beam pointing at the neighbour (right unless last in the group).
          if (i < idxs.length - 1) xb = xa + 7;
          else xa = xb - 7;
        }
        geo.lines.push({ x1: xa - 0.6, y1: lineY(xa) + off + thick, x2: xb + 0.6, y2: lineY(xb) + off + thick });
        i = j + 1;
      }
    }
  });
  return geo;
}
