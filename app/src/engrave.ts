// Keeps marks from landing on notes and on each other. It takes a laid-out score and works out, for every system,
// how far each mark has to move from its usual place (`LayoutResult.shifts`), and then how far apart the staves and
// the systems must be. Marks that are clear where they are do not move. The usual places are the ones of `ScoreView`.
import { textScale } from "./textStyle";
import { computeBeams, crossLane, flagsOf, HEAD_W } from "./beams";
import { ORNAMENT_GLYPH } from "./glyphs";
import { baseOf, FIG_LINE, lyricWidth, LYRIC_LINE, SP, STAFF_H, staffIdx, tabHeight, TAB_LYRIC_DY, type LayoutResult, type LEvent, type LLane, type LMeasure, type LSystem } from "./layout";
import { pageDrop } from "./paginate";
import { placeRow, Skyline, type Wanted } from "./skyline";
import { chordName, changeAt, clefAt, instruments, JUMP_TEXT, keyAt, transposeAt, measureLen, measureNumber, notatedTicks, showsNumber, voiceEvents, partLabel, type Score, type Spanner, type SpPos } from "./types";

/** Names of the things that can be moved. */
export const keys = {
  event: (kind: "text" | "expr", p: number, v: number, m: number, t: number) => `${kind}:${p}:${v}:${m}:${t}`,
  /** The dynamics and hairpins of a staff in a system, and its lyrics: each moves as a row. */
  dynamics: (p: number, sys: number) => `dyn:${p}:${sys}`,
  lyrics: (p: number, sys: number) => `lyr:${p}:${sys}`,
  chords: (sys: number) => `chords:${sys}`,
  line: (p: number, index: number, sys: number) => `line:${p}:${index}:${sys}`,
  /** Rehearsal mark, tempo and system texts of a measure. */
  head: (m: number) => `head:${m}`,
  number: (m: number) => `num:${m}`,
  sign: (m: number) => `sign:${m}`,
  jump: (m: number) => `jump:${m}`,
  slur: (p: number, index: number) => `slur:${p}:${index}`,
};

export const rehearsalWidth = (text: string) => Math.max(20, 10 + text.length * 9);

/** Printed tempo marks. The initial one is only shown when the tempo changes later. */
export const printedTempos = (score: Score) => {
  const changes = score.tempo_changes ?? [];
  return changes.length ? [{ measure: 0, tick: 0, bpm: score.tempo }, ...changes.filter((c) => !c.hidden)] : [];
};

/** Where something written at a tick of a measure starts: at the first event of the first staff from there on. */
export const tickX = (m: LMeasure, tick: number) => {
  const top = Math.min(...m.lanes.map((l) => l.part));
  const first = m.lanes.filter((l) => l.part === top).flatMap((l) => l.events).filter((le) => le.ev.start >= tick).sort((a, b) => a.ev.start - b.ev.start)[0];
  return first ? first.x : m.x + m.headerW + 6;
};

/** Baseline, from the top of the first staff, of the line of rehearsal marks, tempos and system texts. */
export const headY = (score: Score) => -36 - (score.chords?.length ? 18 : 0) - (score.diagrams?.length ? 48 : 0);

/** Where the system texts of a measure start: after the rehearsal mark and the tempo written at their place. */
export const systemTexts = (score: Score, m: LMeasure) => {
  const letter = score.parts[0]?.measures[m.index]?.rehearsal;
  return m.lanes.flatMap((l) => l.events).filter((le) => le.ev.system_text).map((le) => {
    const tempo = printedTempos(score).some((c) => c.measure === m.index && c.tick === le.ev.start);
    const after = letter && le.ev.start === 0 ? m.x + rehearsalWidth(letter) + 8 : le.x - 2;
    return { x: Math.max(le.x - 2, after) + (tempo ? 62 : 0), text: le.ev.system_text!, adjust: le.ev.adjust?.find((a) => a.of === "system") };
  });
};

/** Where the tempo mark of a position starts: after the rehearsal mark of the measure, which sits at its start. */
export const tempoX = (score: Score, m: LMeasure, tick: number) => {
  const x = tickX(m, tick) - 2;
  const letter = score.parts[0]?.measures[m.index]?.rehearsal;
  return letter && tick === 0 ? Math.max(x, m.x + rehearsalWidth(letter) + 8) : x;
};

/** Height of a slur's curve when nothing is in its way. */
export const slurHeight = (x1: number, x2: number) => Math.max(6, Math.min(Math.max(x2 - x1, 8) * 0.1, 16)) * 1.3;

const dynamicWidth = (dynamic: string) => 12 + dynamic.length * 10;

interface Placed {
  x: number;
  up: boolean;
  /** Heads (for slurs) and everything the event takes, from the top of its staff. */
  yTop: number;
  yBot: number;
  top: number;
  bottom: number;
  sys: number;
}

/** Add the boxes of one measure of a voice and remember where its events are. */
function addLane(sky: Skyline, score: Score, own: LLane, tops: number[], m: LMeasure, sys: number, events: Map<string, Placed>) {
  const lane = crossLane(own, tops);
  const percussion = !!score.parts[lane.part].percussion;
  const geo = computeBeams(lane, 0, percussion, !!score.parts[lane.part].mensural);
  lane.events.forEach((le: LEvent, k) => {
    const ev = le.ev;
    const key = `${lane.part}:${lane.voice}:${m.index}:${ev.start}`;
    if (ev.kind !== "note") {
      events.set(key, { x: le.x, up: le.stemUp, yTop: 2 * SP, yBot: 2 * SP, top: SP, bottom: 3 * SP, sys });
      if (ev.fermata) sky.add(le.x - 6, le.x + 18, -22, -6);
      return;
    }
    const ys = ev.pitches.map((p) => STAFF_H + (le.dy ?? 0) - (staffIdx(percussion, p) - le.bottom) * (SP / 2));
    const yTop = Math.min(...ys);
    const yBot = Math.max(...ys);
    // written on another staff: it takes no room of its own staff (that would only push the two apart)
    if (le.cross) {
      events.set(key, { x: le.x, up: le.stemUp, yTop, yBot, top: yTop - 5, bottom: yBot + 5, sys });
      return;
    }
    const base = baseOf(le.pair ? 2 * ev.ticks : notatedTicks(ev)).base;
    const headW = base >= 1920 ? 17 : HEAD_W;
    const up = le.stemUp;
    const flags = le.pair ? 0 : flagsOf(base);
    const length = 3.5 * SP + Math.max(0, flags - 2) * 0.45 * SP;
    const tip = geo.tips.get(k) ?? (up ? yTop - length : yBot + length);
    const left = le.x - (le.accCols ? 3 + 10 * le.accCols : 2);
    sky.add(left, le.x + headW + 2, yTop - 5, yBot + 5);
    let top = yTop - 5;
    let bottom = yBot + 5;
    if (base < 1920) {
      const sx = up ? le.x + headW - 0.6 : le.x + 0.6;
      sky.add(sx - 1.5, sx + (flags && !geo.tips.has(k) ? 9 : 1.5), tip, up ? yBot : yTop);
      top = Math.min(top, tip);
      bottom = Math.max(bottom, tip);
    }
    for (const g of le.graces) sky.add(le.x + g.dx - 2, le.x + g.dx + 10, yTop - 26, yBot + 5);

    // figured bass under the staff, level by level
    if (ev.figures) {
      const n = ev.figures.split(/\s+/).length;
      sky.add(le.x + headW / 2 - 9, le.x + headW / 2 + 9, STAFF_H + 5, STAFF_H + 5 + n * FIG_LINE + 2);
    }
    // fingerings: the top note's over the chord (over the articulations that are there), the bottom one's under it
    if (ev.fingers?.some((f) => f)) {
      const f = ev.fingers;
      const sgn = (ev.articulations ?? []).filter((a) => !ORNAMENT_GLYPH[a]).length;
      const lift = !up && sgn ? 9 + (sgn - 1) * 7 : 0;
      const fx = le.x + headW / 2;
      if (f[f.length - 1] || ev.pitches!.length === 1) {
        sky.add(fx - 5, fx + 5, yTop - 5 - lift - 15, yTop - 5 - lift);
        top = Math.min(top, yTop - 5 - lift - 15);
      }
      if (ev.pitches!.length > 1 && f[0]) {
        sky.add(fx - 5, fx + 5, yBot + 5, yBot + 16);
        bottom = Math.max(bottom, yBot + 16);
      }
    }
    // articulations on the side of the head, ornaments and fermatas over everything (as `ScoreView` draws them)
    const marks = ev.articulations ?? [];
    const signs = marks.filter((a) => !ORNAMENT_GLYPH[a]).length;
    const cx = le.x + headW / 2;
    if (signs) {
      const reach = 9 + (signs - 1) * 7 + 5;
      if (up) sky.add(cx - 6, cx + 6, yBot + 5, yBot + reach);
      else sky.add(cx - 6, cx + 6, yTop - reach, yTop - 5);
      if (up) bottom = Math.max(bottom, yBot + reach);
      else top = Math.min(top, yTop - reach);
    }
    if (marks.some((a) => ORNAMENT_GLYPH[a])) {
      const y = Math.min(yTop, 0) - 8;
      sky.add(cx - 8, cx + 8, y - 10, y + 3);
      top = Math.min(top, y - 10);
    }
    if (ev.fermata) {
      const below = lane.voice % 2 === 1;
      const y = below ? Math.max(bottom, STAFF_H) + 14 : Math.min(top, 0) - 7;
      sky.add(cx - 12, cx + 12, y - 12, y + 4);
      if (below) bottom = y + 4;
      else top = y - 12;
    }
    if (ev.breath) sky.add(le.slotX + le.slotW - 14, le.slotX + le.slotW, -16, 4);
    events.set(key, { x: le.x, up, yTop, yBot, top, bottom, sys });
  });
  // a beam that goes to another staff is between the two
  if (!lane.events.some((e) => e.cross)) for (const l of geo.lines) sky.add(l.x1, l.x2, Math.min(l.y1, l.y2) - 3, Math.max(l.y1, l.y2) + 3);

  // tuplet numbers and brackets
  const groups = new Map<string, number[]>();
  lane.events.forEach((le, k) => {
    const t = le.ev.tuplet;
    if (t) groups.set(`${t.actual}:${t.normal}:${t.start}`, [...(groups.get(`${t.actual}:${t.normal}:${t.start}`) ?? []), k]);
  });
  for (const idxs of groups.values()) {
    const list = idxs.map((k) => lane.events[k]);
    const up = lane.multi ? lane.voice % 2 === 0 : (list.find((le) => le.ev.kind === "note")?.stemUp ?? true);
    const placed = list.map((le) => events.get(`${lane.part}:${lane.voice}:${m.index}:${le.ev.start}`)!);
    const y = up ? Math.min(Math.min(...placed.map((e) => e.top)) - 8, -6) : Math.max(Math.max(...placed.map((e) => e.bottom)) + 8, STAFF_H + 6);
    sky.add(list[0].x - 2, list[list.length - 1].x + HEAD_W + 2, y - 7, y + 7);
  }
}

/** Space left between two staves, and between two systems, when the usual one is not enough. */
const STAFF_GAP = 4;
const SYSTEM_CLEAR = 8;
/** How far below its usual room the last system of a page may reach without leaving for the next one. */
const FOOT_SLACK = 30;
/** The title, from the usual top of the first system. */
const TITLE = { top: -82, bottom: -54, charWidth: 14 };

const shownFirst = (sys: LSystem) => Math.max(0, sys.off?.indexOf(true) === 0 ? sys.off.indexOf(false) : 0);

export function engrave(score: Score, layout: LayoutResult): LayoutResult {
  const shifts = new Map<string, number>();
  const slurs = new Map<string, number>();
  const events = new Map<string, Placed>();
  const skies: Skyline[][] = layout.systems.map(() => score.parts.map(() => new Skyline()));
  const measures = new Map<number, { sys: number; m: LMeasure }>();
  const move = (key: string, shift: number) => {
    if (shift) shifts.set(key, shift);
  };

  // ---- what cannot move: staves, notes and what hangs on them
  layout.systems.forEach((sys, si) => {
    const first = sys.measures[0];
    const last = sys.measures[sys.measures.length - 1];
    score.parts.forEach((part, pi) => {
      if (sys.off?.[pi]) return;
      const sky = skies[si][pi];
      sky.add(first.x, last.x + last.width, 0, STAFF_H);
      if (part.tab_only) return;
      // the treble clef reaches past the staff
      if (!part.percussion && clefAt(part, first.index, 0).startsWith("treble")) sky.add(first.x + 4, first.x + 30, -13, STAFF_H + 14);
      // the instrument name, where `ScoreView` writes it
      if (!part.joined && (si === 0 || instruments(score).length > 1)) sky.add(first.x + 4, first.x + 6 + (si === 0 ? partLabel(part, first.index) : changeAt(part, first.index)?.name ?? part.name).length * 5, -29, -18);
    });
    if (si === 0 && score.composer) {
      const right = layout.width - (layout.right ?? 30) - 10;
      const big = textScale(score, "composer");
      skies[0][shownFirst(sys)]?.add(right - score.composer.length * 7 * big, right, -32 - 11 * big, -29);
    }
    if (si === 0 && score.lyricist) {
      const left = (layout.left ?? 30) + 10;
      const big = textScale(score, "lyricist");
      skies[0][shownFirst(sys)]?.add(left, left + score.lyricist.length * 7 * big, -32 - 11 * big, -29);
    }
    for (const m of sys.measures) {
      measures.set(m.index, { sys: si, m });
      for (const lane of m.lanes) addLane(skies[si][lane.part], score, lane, layout.staffTops(sys), m, si, events);
      // the name of the instrument a player changes to, where `ScoreView` writes it
      score.parts.forEach((part, pi) => {
        const change = !part.joined && !sys.off?.[pi] && part.instrument_changes?.find((c) => c.measure === m.index);
        if (change) skies[si][pi].add(m.x + (m.firstInSystem ? m.headerW : 0) + 6, m.x + (m.firstInSystem ? m.headerW : 0) + 6 + change.name.length * 6, -30, -17);
      });
      if ((m.restSpan ?? 0) > 1) score.parts.forEach((_, pi) => !sys.off?.[pi] && skies[si][pi].add(m.x + (m.headerW + m.width) / 2 - 10, m.x + (m.headerW + m.width) / 2 + 10, -20, -3));
    }
  });

  const placedAt = (part: number, voice: number, pos: SpPos) => {
    const measure = score.parts[part]?.measures[pos.measure];
    const e = (measure ? voiceEvents(measure, voice) : null)?.find((x) => x.start <= pos.tick && pos.tick < x.start + x.ticks);
    return e ? events.get(`${part}:${voice}:${pos.measure}:${e.start}`) : undefined;
  };
  const edges = (si: number) => {
    const ms = layout.systems[si].measures;
    return { left: ms[0].x + ms[0].headerW + 8, right: ms[ms.length - 1].x + ms[ms.length - 1].width - 6 };
  };
  /** The stretch a line covers in each system it crosses. */
  const stretches = (part: number, sp: Spanner): { sys: number; x1: number; x2: number }[] => {
    const a = placedAt(part, sp.voice, sp.start);
    if (!a) return [];
    let endX: number;
    let endSys: number;
    if (sp.end.tick >= measureLen(score, sp.end.measure)) {
      const box = measures.get(sp.end.measure);
      if (!box) return [];
      endX = box.m.x + box.m.width - 5;
      endSys = box.sys;
    } else {
      const b = placedAt(part, sp.voice, sp.end);
      if (!b) return [];
      endX = b.x - 3;
      endSys = b.sys;
    }
    const out = [];
    for (let si = a.sys; si <= endSys; si++) out.push({ sys: si, x1: si === a.sys ? a.x - 2 : edges(si).left, x2: si === endSys ? endX : edges(si).right });
    return out;
  };

  // ---- slurs: they arch higher when notes in between would cross them
  const voices = new Map<string, Placed[]>();
  for (const [key, e] of events) {
    const [part, voice] = key.split(":");
    const group = `${part}:${voice}:${e.sys}`;
    const list = voices.get(group);
    if (list) list.push(e);
    else voices.set(group, [e]);
  }
  score.parts.forEach((part, pi) => {
    if (part.tab_only) return;
    (part.spanners ?? []).forEach((sp, i) => {
      if (sp.kind !== "slur") return;
      const a = placedAt(pi, sp.voice, sp.start);
      const b = placedAt(pi, sp.voice, sp.end);
      if (!a || !b || a.sys !== b.sys) return;
      const below = a.up;
      const x1 = a.x + HEAD_W / 2;
      const x2 = b.x + HEAD_W / 2;
      const y1 = below ? a.yBot + 5 : a.yTop - 5;
      const y2 = below ? b.yBot + 5 : b.yTop - 5;
      let height = slurHeight(x1, x2);
      for (const e of voices.get(`${pi}:${sp.voice}:${a.sys}`) ?? []) {
        const x = e.x + HEAD_W / 2;
        if (x <= x1 + 4 || x >= x2 - 4) continue;
        const t = (x - x1) / (x2 - x1);
        const line = y1 + (y2 - y1) * t;
        const over = below ? e.bottom - line : line - e.top;
        if (over + 3 > 0) height = Math.max(height, (over + 3) / (3 * t * (1 - t)));
      }
      height = Math.min(height, 70);
      if (height > slurHeight(x1, x2) + 0.5) slurs.set(keys.slur(pi, i), height);
      const at = (t: number) => y1 + (y2 - y1) * t + (below ? 1 : -1) * 3 * t * (1 - t) * height;
      for (let n = 0; n < 8; n++) skies[a.sys][pi].add(x1 + ((x2 - x1) * n) / 8, x1 + ((x2 - x1) * (n + 1)) / 8, Math.min(at(n / 8), at((n + 1) / 8)) - 1, Math.max(at(n / 8), at((n + 1) / 8)) + 1);
    });
  });

  // ---- the marks, from the ones that stay closest to the staff outwards
  layout.systems.forEach((sys: LSystem, si) => {
    // what goes above the system is written over its first staff shown
    const topPart = shownFirst(sys);
    score.parts.forEach((part, pi) => {
      if (part.tab_only || sys.off?.[pi]) return;
      const sky = skies[si][pi];
      const up = (key: string, x1: number, x2: number, y1: number, y2: number) => {
        const shift = sky.pushUp(x1, x2, y1, y2);
        sky.add(x1, x2, y1 + shift, y2 + shift);
        move(key, shift);
      };
      const down = (key: string, x1: number, x2: number, y1: number, y2: number, from = 0) => {
        const shift = from + sky.pushDown(x1, x2, y1 + from, y2 + from);
        sky.add(x1, x2, y1 + shift, y2 + shift);
        move(key, shift);
      };
      const lineStretches = (wanted: (sp: Spanner) => boolean) =>
        (part.spanners ?? []).flatMap((sp, i) => (wanted(sp) ? stretches(pi, sp).filter((s) => s.sys === si).map((s) => ({ ...s, sp, i })) : []));
      const eachEvent = (f: (m: LMeasure, lane: LLane, le: LEvent) => void) => {
        for (const m of sys.measures) for (const lane of m.lanes) if (lane.part === pi) for (const le of lane.events) f(m, lane, le);
      };

      // above
      for (const s of lineStretches((sp) => ["trill", "ottava8va", "ottava15ma", "ritardando", "accelerando"].includes(sp.kind))) {
        const y = s.sp.kind === "trill" ? -14 : -20;
        up(keys.line(pi, s.i, si), s.x1, s.x2, y - 7, y + 7);
      }
      if (pi === topPart) {
        for (const m of sys.measures) {
          const n = measureNumber(score, m.index);
          if (n !== null && showsNumber(score.numbering, n, m.firstInSystem)) up(keys.number(m.index), m.x + m.headerW + 4, m.x + m.headerW + 4 + String(n).length * 6, -30, -20);
        }
      }
      eachEvent((m, lane, le) => {
        const text = le.ev.text;
        if (text) {
          const big = textScale(score, "staff", le.ev.adjust?.find((a) => a.of === "text"));
          up(keys.event("text", pi, lane.voice, m.index, le.ev.start), le.x - 2, le.x - 2 + text.length * 6 * big, -14 - 10 * big, -11);
        }
      });
      if (pi === topPart) {
        for (const m of sys.measures) {
          const cur = score.parts[0].measures[m.index];
          if (cur?.markers?.some((k) => k === "Segno" || k === "Coda")) {
            const x = m.x + (m.firstInSystem ? m.headerW : 0) + 16;
            up(keys.sign(m.index), x, x + 18, -30, -10);
          }
          const words = [...(cur?.markers ?? []).filter((k) => k === "ToCoda").map(() => "To Coda"), ...(cur?.markers ?? []).filter((k) => k === "Fine").map(() => "Fine"), ...(cur?.jump ? [JUMP_TEXT[cur.jump]] : [])].join("  ");
          if (words) up(keys.jump(m.index), m.x + m.width - 4 - words.length * 6, m.x + m.width - 4, -21, -7);
        }
        (score.parts[0].spanners ?? []).forEach((sp, i) => {
          // a volta covers whole measures, from barline to barline
          if (sp.kind !== "volta") return;
          const covered = sys.measures.filter((m) => m.index >= sp.start.measure && m.index <= sp.end.measure);
          if (covered.length) up(keys.line(0, i, si), covered[0].x, covered[covered.length - 1].x + covered[covered.length - 1].width, -40, -26);
        });
        // chord symbols share one height along the system
        const chords: Wanted[] = (score.chords ?? []).flatMap((c) => {
          const m = sys.measures.find((x) => x.index === c.measure);
          if (!m) return [];
          const x = tickX(m, c.tick) - 2;
          return [{ key: "", x1: x, x2: x + chordName(c, keyAt(score, c.measure), transposeAt(score, score.parts[0], c.measure)).length * 8 * textScale(score, "chord"), y1: -8 - 11 * textScale(score, "chord"), y2: -5 }];
        });
        move(keys.chords(si), placeRow(sky, chords, "up"));
        // the fretboard diagrams sit above the chord symbols (same numbers as in ScoreView)
        for (const d of score.diagrams ?? []) {
          const m = sys.measures.find((x) => x.index === d.measure);
          if (!m) continue;
          const w = (d.frets.length - 1) * 6;
          const x = tickX(m, d.tick) + 6 - w / 2;
          sky.add(x - 10, x + w + 4, -34 - 28 - 9, -26);
        }
        // and so do the mark, the tempo and the system texts of each measure
        const y = headY(score);
        for (const m of sys.measures) {
          const row: Wanted[] = [];
          const letter = score.parts[0].measures[m.index]?.rehearsal;
          if (letter) {
            const big = textScale(score, "rehearsal", score.parts[0].measures[m.index].rehearsal_adjust);
            row.push({ key: "", x1: m.x, x2: m.x + rehearsalWidth(letter) * big, y1: y + 5 - 20 * big, y2: y + 5 });
          }
          for (const c of printedTempos(score).filter((c) => c.measure === m.index)) {
            const x = tempoX(score, m, c.tick);
            row.push({ key: "", x1: x, x2: x + 56, y1: y - 13, y2: y + 3 });
          }
          for (const t of systemTexts(score, m)) {
            const big = textScale(score, "system", t.adjust);
            row.push({ key: "", x1: t.x, x2: t.x + t.text.length * 8 * big, y1: y - 12 * big, y2: y + 4 });
          }
          if (row.length) move(keys.head(m.index), placeRow(sky, row, "up"));
        }
      }

      // below: dynamics and hairpins in one row
      const row: Wanted[] = [];
      eachEvent((_, __, le) => {
        if (le.ev.dynamic) row.push({ key: "", x1: le.x - 2, x2: le.x - 2 + dynamicWidth(le.ev.dynamic), y1: STAFF_H + 14, y2: STAFF_H + 36 });
      });
      for (const s of lineStretches((sp) => sp.kind === "crescendo" || sp.kind === "decrescendo")) row.push({ key: "", x1: s.x1 + 2, x2: s.x2, y1: STAFF_H + 20, y2: STAFF_H + 32 });
      const dynamics = placeRow(sky, row, "down");
      move(keys.dynamics(pi, si), dynamics);
      eachEvent((m, lane, le) => {
        const text = le.ev.expression;
        if (!text) return;
        const x = le.x - 2 + (le.ev.dynamic ? dynamicWidth(le.ev.dynamic) : 0);
        const big = textScale(score, "expression", le.ev.adjust?.find((a) => a.of === "expression"));
        down(keys.event("expr", pi, lane.voice, m.index, le.ev.start), x, x + text.length * 6 * big, STAFF_H + 34 - 10 * big, STAFF_H + 34 + 4 * big, le.ev.dynamic ? dynamics : 0);
      });
      for (const s of lineStretches((sp) => sp.kind === "ottava8vb" || sp.kind === "ottava15mb")) down(keys.line(pi, s.i, si), s.x1, s.x2, STAFF_H + 33, STAFF_H + 47);
      const lyrics: Wanted[] = [];
      eachEvent((_, __, le) => {
        for (const l of le.ev.lyrics ?? []) {
          const w = lyricWidth(l.text, l.syllabic) / 2;
          const y = STAFF_H + 46 + l.verse * LYRIC_LINE;
          lyrics.push({ key: "", x1: le.x + HEAD_W / 2 - w, x2: le.x + HEAD_W / 2 + w, y1: y - 9, y2: y + 3 });
        }
      });
      // all verses move together: one verse must not count as an obstacle of the next
      const lyricShift = lyrics.reduce((a, w) => Math.max(a, sky.pushDown(w.x1, w.x2, w.y1, w.y2)), 0);
      for (const w of lyrics) sky.add(w.x1, w.x2, w.y1 + lyricShift, w.y2 + lyricShift);
      move(keys.lyrics(pi, si), lyricShift);
      // the pedal sign is much taller than the line that follows it
      for (const s of lineStretches((sp) => sp.kind === "pedal")) {
        const sign = Math.min(s.x1 + 34, s.x2);
        move(keys.line(pi, s.i, si), placeRow(sky, [
          { key: "", x1: s.x1, x2: sign, y1: STAFF_H + 33, y2: STAFF_H + 57 },
          { key: "", x1: sign, x2: s.x2, y1: STAFF_H + 46, y2: STAFF_H + 58 },
        ], "down"));
      }
    });
  });

  // ---- staves and systems move apart where the usual room is not enough
  const usual = layout.systems.map((s) => layout.staffTops(s).map((y) => y - s.top));
  // a tablature staff under the part also takes room
  score.parts.forEach((part, pi) => {
    if (!part.tuning || part.percussion || part.tab_only) return;
    layout.systems.forEach((sys, si) => {
      const last = sys.measures[sys.measures.length - 1];
      skies[si][pi].add(sys.measures[0].x, last.x + last.width, STAFF_H, layout.tabDy + tabHeight(part.tuning!.length) + 6);
    });
  });
  score.parts.forEach((part, pi) => {
    if (!part.tab_only) return;
    for (const sp of part.spanners ?? []) {
      if (sp.kind !== "crescendo" && sp.kind !== "decrescendo") continue;
      for (const s of stretches(pi, sp)) skies[s.sys][pi].add(s.x1, s.x2, STAFF_H + 20, STAFF_H + 38 + TAB_LYRIC_DY);
    }
  });
  const systems: LSystem[] = [];
  layout.systems.forEach((sys, si) => {
    const offsets = usual[si].slice();
    const shown = offsets.map((_, pi) => pi).filter((pi) => !sys.off?.[pi]);
    for (let k = 1; k < shown.length; k++) {
      const [above, pi] = [shown[k - 1], shown[k]];
      const wanted = offsets[above] + skies[si][above].clearance(skies[si][pi], STAFF_GAP);
      offsets[pi] = Math.max(offsets[above] + (usual[si][pi] - usual[si][above]), wanted);
    }
    // a staff left out stays on the one above it (or the first shown)
    offsets.forEach((_, pi) => sys.off?.[pi] && (offsets[pi] = offsets[shown.filter((j) => j < pi).pop() ?? shown[0]]));
    const firstShown = shown[0] ?? 0;
    const lastShown = shown[shown.length - 1] ?? 0;
    const lastStaff = offsets[offsets.length - 1] ?? 0;
    const [highest] = skies[si][firstShown]?.extent(0, STAFF_H) ?? [0];
    const rise = -highest;
    let underTitle = 0;
    if (si === 0 && score.title) {
      const title = new Skyline();
      const big = textScale(score, "title");
      const half = (score.title.length * TITLE.charWidth * big) / 2;
      // a bigger title grows upwards from its baseline, and a little below it
      title.add(layout.width / 2 - half, layout.width / 2 + half, TITLE.top, TITLE.bottom + 6 * (big - 1));
      if (score.subtitle) {
        const wide = (score.subtitle.length * 8 * textScale(score, "subtitle")) / 2;
        title.add(layout.width / 2 - wide, layout.width / 2 + wide, -55, -34);
      }
      if (skies[0][firstShown]) underTitle = title.clearance(skies[0][firstShown], 2);
    }
    let top: number;
    if (si === 0) {
      top = sys.top + pageDrop({ ...sys, rise, underTitle }, true);
    } else {
      const prev = systems[si - 1];
      const prevLast = prev.offsets![prev.offsets!.length - 1] ?? 0;
      const prevShown = Math.max(0, score.parts.map((_, i) => i).filter((i) => !layout.systems[si - 1].off?.[i]).pop() ?? 0);
      const need = prevLast + skies[si - 1][prevShown].clearance(skies[si][firstShown], SYSTEM_CLEAR);
      const pitch = sys.top - layout.systems[si - 1].top;
      const grown = prevLast - (usual[si - 1][prevShown] ?? 0);
      top = prev.top + Math.max(pitch + grown, need + (sys.frame?.height ?? 0));
    }
    const nextTop = layout.systems[si + 1]?.top;
    const pitch = nextTop !== undefined ? nextTop - sys.top - (layout.systems[si + 1].frame?.height ?? 0) : layout.height - sys.top;
    const [, lowest] = skies[si][lastShown]?.extent(0, STAFF_H) ?? [0, STAFF_H];
    // what it takes on a page: the usual room, or more when something reaches into the bottom margin
    const height = Math.max(pitch - 70 + lastStaff - (usual[si][offsets.length - 1] ?? 0), lastStaff + lowest - FOOT_SLACK);
    systems.push({ ...sys, top, offsets, height, rise, underTitle });
  });

  const end = systems[systems.length - 1];
  const height = end ? end.top + end.height! + 70 : layout.height;
  return {
    ...layout,
    systems,
    height,
    shifts,
    slurs,
    staffTops: (s) => (s.offsets ? s.offsets.map((o) => s.top + o) : layout.staffTops(s)),
  };
}
