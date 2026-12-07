import { drumPos } from "./drum";
import { pageGeometry } from "./paginate";
import { tremoloPair, ClefKind, clefAt, instruments, EventData, measureLen, PPQ, notatedTicks, partKeyAt, PartKey, Pitch, pitchMidi, Score, timeAt, TimeSig, Transpose, voiceCount, voiceEvents } from "./types";

/** Height of one level of figured bass. */
export const FIG_LINE = 11;
export const SP = 10; // staff space in px
export const STAFF_H = SP * 4;
const PART_GAP = 56;
/** Space between two staves of one instrument. */
export const JOINED_GAP = 40;
const SYSTEM_GAP = 70;
/** Extra space between systems when chord symbols are drawn above the first staff. */
const CHORD_GAP = 30;
const DIAGRAM_GAP = 40;
/** Height of one verse line of lyrics, and the approximate width of one lyric character. */
export const LYRIC_LINE = 14;
export const LYRIC_CHAR_W = 6.2;
/** Extra distance of lyrics and dynamics below a tablature-only part (its stems and tuplet numbers take the room under the staff). */
export const TAB_LYRIC_DY = 10;

/** Width a lyric syllable needs, with room for the hyphen that follows it. */
export const lyricWidth = (text: string, syllabic: string) => text.length * LYRIC_CHAR_W + (syllabic === "begin" || syllabic === "middle" ? 8 : 4);

export interface LAccidental {
  pitchIndex: number; // index in ev.pitches
  alter: number;
  col: number;
}

/** A grace note placed: `dx` is its head's left edge, relative to the one of its note. */
export interface LGrace {
  dx: number;
  accs: LAccidental[];
}

/** Scale of grace notes and the width one takes (more with an accidental). */
export const GRACE_SCALE = 0.62;
const GRACE_W = 11;
const GRACE_ACC_W = 7;
const graceWidth = (graces: LGrace[]) => (graces.length ? graces.reduce((a, g) => a + GRACE_W + (g.accs.length ? GRACE_ACC_W : 0), 3) : 0);

/** Room taken by the wavy line of an arpeggio. */
const ARP_W = 9;

export interface LEvent {
  /** First or second note of a two-note tremolo. */
  pair?: "first" | "second";
  /** Where the arpeggio line goes, relative to the notehead. */
  arpDx?: number;
  graces: LGrace[];
  ev: EventData;
  voice: number;
  x: number; // notehead left edge
  slotX: number;
  slotW: number;
  accs: LAccidental[];
  accCols: number;
  stemUp: boolean;
  /** Bottom staff line of the clef in force at this event (of the staff it is written on). */
  bottom: number;
  /** Staves up or down it is written on, and (set when drawing) how far that is from its own staff. */
  cross?: number;
  dy?: number;
}

export interface LBeam {
  from: number; // inclusive indices into the lane's event list
  to: number;
  stemUp: boolean;
  /** Between two staves: the beam goes in the middle and each note reaches it from its side. */
  knee?: boolean;
}

/** One voice of one staff inside a measure. */
export interface LLane {
  part: number;
  voice: number;
  /** True when the staff has more than one voice in this measure (stems/rests are split). */
  multi: boolean;
  events: LEvent[];
  beams: LBeam[];
}

export interface LMeasure {
  index: number;
  x: number;
  width: number;
  firstInSystem: boolean;
  showTime: boolean;
  /** A key change is drawn at the start of the measure (not for the first measure of a system, which has the full key signature). */
  showKey: boolean;
  /** More than one measure of rests in a row drawn as one block: how many (the measure then has no lanes). */
  restSpan?: number;
  /** Time signature in force (drawn when `showTime`). */
  time: TimeSig;
  headerW: number;
  lanes: LLane[];
  /** Clef changes drawn in this measure (a change at the start of the next one goes before its barline). */
  clefs: { part: number; clef: ClefKind; x: number }[];
}

export interface LSystem {
  /** Staves left out of this system because their instrument only rests in it. */
  off?: boolean[];
  /** Laid out but not on this page: it only keeps the geometry of what crosses to and from the visible systems. */
  hidden?: boolean;
  /** Top of every staff from the top of the system, and the room the system takes (set by `engrave`). */
  offsets?: number[];
  height?: number;
  /** How far above its top things reach, and (first system) how much it must come down to clear the title. */
  rise?: number;
  underTitle?: number;
  /** A page break was put after its last measure. */
  pageBreak?: boolean;
  /** Text box between the previous system and this one (its height in layout units). */
  frame?: { measure: number; height: number; text?: string };
  top: number; // y of first part's top staff line
  measures: LMeasure[];
}

export interface LayoutResult {
  width: number;
  height: number;
  systems: LSystem[];
  /** Staves drawn when this is the view of a part. */
  only?: number[];
  staffTops: (system: LSystem) => number[];
  /** Top of the first system (the page margin and the title above it) and the side margins. */
  top?: number;
  left?: number;
  right?: number;
  /** How far marks were moved from their usual place to be clear of the rest, and the height of slurs that had to
   *  arch higher (see `engrave`). */
  shifts?: Map<string, number>;
  slurs?: Map<string, number>;
  /** Pages one under another, when the screen shows them. */
  pages?: { y: number; height: number }[];
  /** Distance from the top of a staff to the top of its tablature staff (parts with a tuning). */
  tabDy: number;
}

/** Line spacing of a tablature staff and the height of the 6-line staff drawn under a part. */
export const TAB_SP = 8;
export const tabHeight = (lines: number) => (lines - 1) * TAB_SP;

const SHARP_ORDER = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
const FLAT_ORDER = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F

/** Naturals needed to cancel the key `prev` when going to `next`: all of them if the sign changes, else the surplus. */
export function cancelledSigns(prev: number, next: number): number {
  if (!prev) return 0;
  return Math.sign(prev) !== Math.sign(next) ? Math.abs(prev) : Math.max(0, Math.abs(prev) - Math.abs(next));
}

export function keyAlter(fifths: number, step: number): number {
  if (fifths > 0) return SHARP_ORDER.slice(0, fifths).includes(step) ? 1 : 0;
  if (fifths < 0) return FLAT_ORDER.slice(0, -fifths).includes(step) ? -1 : 0;
  return 0;
}

/** Diatonic index of the bottom staff line for each clef (E4 treble, G2 bass, F3 alto, D3 tenor). */
const BOTTOM_LINE = { treble: 30, bass: 18, alto: 24, tenor: 22 };
export const bottomLineIndex = (clef: ClefKind) => BOTTOM_LINE[clef];

/** Room a small clef takes in front of a note or a barline. */
const SMALL_CLEF_W = 24;

export const diatonic = (p: Pitch) => p.octave * 7 + p.step;

/** Index on the staff (same scale as `bottomLineIndex`): drum notes use a fixed position table. */
export const staffIdx = (percussion: boolean, p: Pitch) => (percussion ? bottomLineIndex("treble") + drumPos(pitchMidi(p)) : diatonic(p));

/** Split a duration (breve to 64th, up to two dots) into base value and number of dots. */
export function baseOf(ticks: number): { base: number; dots: number } {
  let v = 3840;
  while (v >= 30) {
    if (ticks === v) return { base: v, dots: 0 };
    if (ticks === v + v / 2) return { base: v, dots: 1 };
    if (ticks === v + v / 2 + v / 4) return { base: v, dots: 2 };
    v /= 2;
  }
  return { base: ticks, dots: 0 };
}

const slotWeight = (ticks: number) => 22 + 34 * Math.sqrt(ticks / 480);

/** Ticks per beaming group for the time signature. */
function beamSpan(num: number, den: number): number {
  if (den === 8) return num === 3 ? 1440 : 720;
  return 1920 / den;
}

const midOf = (ev: EventData, percussion = false) => {
  if (ev.kind !== "note") return null;
  const ids = ev.pitches.map((p) => staffIdx(percussion, p));
  return (Math.min(...ids) + Math.max(...ids)) / 2;
};

/**
 * Where a higher voice has a head on the same line or space as a head of a lower voice that is
 * sounding at the same time, move the higher voice sideways so both stay readable.
 */
function applyVoiceOffsets(lanes: LLane[], percussion: boolean[]) {
  const HEAD = 12;
  for (const lane of lanes) {
    if (lane.voice === 0) continue;
    for (const le of lane.events) {
      if (le.ev.kind !== "note") continue;
      const mine = le.ev.pitches.map((p) => staffIdx(percussion[lane.part], p));
      const clash = lanes.some(
        (o) =>
          o.part === lane.part &&
          o.voice < lane.voice &&
          o.events.some((oe) => {
            if (oe.ev.kind !== "note") return false;
            const sounding = oe.ev.start <= le.ev.start && le.ev.start < oe.ev.start + oe.ev.ticks;
            return sounding && oe.ev.pitches.some((q) => mine.some((a) => Math.abs(a - staffIdx(percussion[lane.part], q)) <= 1));
          }),
      );
      if (clash) le.x += HEAD;
    }
  }
}

/** Options of `layoutScore`. */
export interface LayoutOptions {
  /** Draw runs of two or more measures of rests as one block with a number (as parts are printed). */
  multiRests?: boolean;
  /** Draw only these staves (the view of a part); everything keeps its index. */
  only?: number[];
}

export function layoutScore(score: Score, width?: number, opts: LayoutOptions = {}): LayoutResult {
  const page = pageGeometry(score.page);
  const pageWidth = width ?? page.width;
  const breakAfter = (m: number) => score.parts[0]?.measures[m]?.layout_break;
  const nMeasures = Math.max(...score.parts.map((p) => p.measures.length));
  const inView = (i: number) => !opts.only || opts.only.includes(i);
  const viewed = score.parts.filter((_, i) => inView(i));
  // Transposing staves read their own key; the header is as wide as the widest one.
  const partKey = (p: { transpose?: Transpose; key?: PartKey }, m: number) => partKeyAt(score, p, m);
  const keyBlockW = (n: number) => (n ? n * 11 + 8 : 0);
  const sysKeyW = (idx: number) => keyBlockW(Math.max(...viewed.map((p) => Math.abs(partKey(p, idx)))));
  /** Signs drawn where the key changes: naturals for what is cancelled, then the new signs. */
  const changeSigns = (idx: number, p: { transpose?: Transpose; key?: PartKey }) => (partKey(p, idx) === partKey(p, idx - 1) ? 0 : cancelledSigns(partKey(p, idx - 1), partKey(p, idx)) + Math.abs(partKey(p, idx)));
  /** The key changes at this measure in the score or in any part with a key of its own. */
  const isKeyChange = (idx: number) => idx > 0 && viewed.some((p) => partKey(p, idx) !== partKey(p, idx - 1));
  const changeW = (idx: number) => (isKeyChange(idx) ? keyBlockW(Math.max(...viewed.map((p) => changeSigns(idx, p)))) : 0);
  const clefW = 42;
  const staffRanges = instruments(score);
  /** A move to another staff counts only within a pitched instrument. */
  const crossOf = (pi: number, cross?: number) => {
    const t = pi + (cross ?? 0);
    const ok = !!cross && !!staffRanges.find((r) => r.includes(pi))?.includes(t) && [pi, t].every((i) => !score.parts[i].percussion && !score.parts[i].tuning);
    return ok ? cross! : 0;
  };
  const timeW = 30;
  const hasTime = (idx: number) => idx === 0 || (score.time_changes ?? []).some((c) => c.measure === idx);

  interface Prepared {
    index: number;
    onsets: number[];
    slotW: number[];
    accCols: number[];
    graceW: number[];
    lanes: LLane[];
    contentW: number;
    time: TimeSig;
    restSpan?: number;
    /** Clef changes before the note of an onset, and before the closing barline (`onset` -1). */
    clefs: { part: number; clef: ClefKind; onset: number }[];
  }

  const prepared: Prepared[] = [];
  for (let m = 0; m < nMeasures; m++) {
    const mlen = measureLen(score, m);
    const span = beamSpan(timeAt(score, m).num, timeAt(score, m).den);
    const lanes: LLane[] = [];

    score.parts.forEach((p, pi) => {
      if (!inView(pi)) return;
      const meas = p.measures[m];
      // in a pick-up bar the beats count from its end
      const beatOffset = m === 0 ? Math.max(0, (score.time.num * PPQ * 4) / score.time.den - mlen) : 0;
      const bottomAt = (tick: number) => bottomLineIndex(p.percussion ? "treble" : clefAt(p, m, tick));
      const nv = meas ? voiceCount(meas) : 1;
      const multi = nv > 1;
      const partLanes: LLane[] = [];
      for (let v = 0; v < nv; v++) {
        const evs = meas ? voiceEvents(meas, v) : null;
        if (!evs && v > 0) continue;
        const events: LEvent[] = (evs ?? []).map((ev) => {
          const mid = midOf(ev, p.percussion);
          const cross = ev.kind === "note" ? crossOf(pi, ev.cross) : 0;
          const bottom = cross ? bottomLineIndex(clefAt(score.parts[pi + cross], m, ev.start)) : bottomAt(ev.start);
          const stemUp = ev.stem ? ev.stem === "up" : multi ? v % 2 === 0 : mid !== null ? mid - bottom < 4 : false;
          return { ev, voice: v, x: 0, slotX: 0, slotW: 0, accs: [], accCols: 0, stemUp, bottom, graces: [], ...(cross ? { cross } : {}) };
        });
        // the two notes of a tremolo are drawn as one figure: same stem direction
        events.forEach((le, i) => {
          if (tremoloPair(le.ev, events[i + 1]?.ev) === null) return;
          le.pair = "first";
          events[i + 1].pair = "second";
          events[i + 1].stemUp = le.stemUp;
        });
        partLanes.push({ part: pi, voice: v, multi, events, beams: [] });
      }

      // Accidentals: one running state per staff and measure, in time order across voices.
      const all = partLanes.flatMap((l) => l.events).sort((a, b) => a.ev.start - b.ev.start || a.voice - b.voice);
      const state = new Map<number, number>(); // diatonic idx -> current alter
      for (const le of all) {
        const ev = le.ev;
        if (ev.kind !== "note") continue;
        if (p.percussion) {
          le.graces = (ev.grace ?? []).map(() => ({ dx: 0, accs: [] }));
          continue;
        }
        // grace notes come first and share the accidentals of the measure
        if (!p.tab_only) {
          le.graces = (ev.grace ?? []).map((grace) => {
            const accs: LAccidental[] = [];
            grace.pitches.forEach((pitch, i) => {
              const idx = diatonic(pitch);
              if ((state.get(idx) ?? keyAlter(partKey(p, m), pitch.step)) !== pitch.alter) accs.push({ pitchIndex: i, alter: pitch.alter, col: 0 });
              state.set(idx, pitch.alter);
            });
            return { dx: 0, accs };
          });
        }
        const accs: LAccidental[] = [];
        ev.pitches.forEach((pitch, i) => {
          const idx = diatonic(pitch);
          const cur = state.get(idx) ?? keyAlter(partKey(p, m), pitch.step);
          if (cur !== pitch.alter) accs.push({ pitchIndex: i, alter: pitch.alter, col: 0 });
          state.set(idx, pitch.alter);
        });
        // Stack accidentals of a chord from the top; a column is reused when >= a sixth apart.
        const order = [...accs].sort((a, b) => diatonic(ev.pitches[b.pitchIndex]) - diatonic(ev.pitches[a.pitchIndex]));
        const colPos: number[][] = [];
        for (const a of order) {
          const pos = diatonic(ev.pitches[a.pitchIndex]);
          let c = colPos.findIndex((list) => list.every((q) => Math.abs(q - pos) >= 6));
          if (c < 0) {
            colPos.push([]);
            c = colPos.length - 1;
          }
          colPos[c].push(pos);
          a.col = c;
        }
        le.accs = accs;
        le.accCols = colPos.length;
      }

      // Beam groups per lane: consecutive eighth-or-shorter notes inside the same beat group.
      for (const lane of partLanes) {
        const evs = lane.events;
        let startIdx = -1;
        const close = (end: number) => {
          if (startIdx >= 0 && end - startIdx >= 1) {
            let sum = 0;
            for (let k = startIdx; k <= end; k++) sum += (midOf(evs[k].ev, p.percussion) ?? 0) - evs[k].bottom;
            // a direction chosen on any note of the group turns the whole beam
            const chosen = evs.slice(startIdx, end + 1).find((e) => e.ev.stem)?.ev.stem;
            const up = chosen ? chosen === "up" : multi ? lane.voice % 2 === 0 : sum / (end - startIdx + 1) < 4;
            for (let k = startIdx; k <= end; k++) evs[k].stemUp = up;
            lane.beams.push({ from: startIdx, to: end, stemUp: up });
          }
          startIdx = -1;
        };
        evs.forEach((le, k) => {
          const eligible = le.ev.kind === "note" && !le.pair && le.ev.beam !== "none" && baseOf(notatedTicks(le.ev)).base <= 240;
          if (!eligible) return close(k - 1);
          // the same rule as `engraving::joins` in the core
          const same = startIdx >= 0 && (le.ev.beam === "mid" || Math.floor((evs[k - 1].ev.start + beatOffset) / span) === Math.floor((le.ev.start + beatOffset) / span));
          const contiguous = startIdx >= 0 && evs[k - 1].ev.start + evs[k - 1].ev.ticks === le.ev.start;
          if (startIdx >= 0 && !(same && contiguous && le.ev.beam !== "begin")) close(k - 1);
          if (startIdx < 0) startIdx = k;
        });
        close(evs.length - 1);
      }
      lanes.push(...partLanes);
    });

    const onsetSet = new Set<number>();
    for (const l of lanes) l.events.forEach((le) => onsetSet.add(le.ev.start));
    const onsets = [...onsetSet].sort((a, b) => a - b);
    const accCols = onsets.map(() => 0);
    for (const l of lanes) for (const le of l.events) {
      const oi = onsets.indexOf(le.ev.start);
      accCols[oi] = Math.max(accCols[oi], le.accCols);
    }
    const graceW = onsets.map(() => 0);
    for (const l of lanes) for (const le of l.events) {
      const oi = onsets.indexOf(le.ev.start);
      graceW[oi] = Math.max(graceW[oi], graceWidth(le.graces) + (le.ev.arpeggio ? ARP_W : 0));
    }
    // A syllable must fit under its note: widen the slot when the text is longer than the note.
    const lyricW = onsets.map(() => 0);
    for (const l of lanes) for (const le of l.events) {
      const w = Math.max(0, ...(le.ev.lyrics ?? []).map((y) => lyricWidth(y.text, y.syllabic)));
      const oi = onsets.indexOf(le.ev.start);
      lyricW[oi] = Math.max(lyricW[oi], w);
    }
    // Clef changes: before the first note from their tick on; after the last one, or at the start of the next
    // measure, they go before the barline.
    const clefs = score.parts.flatMap((p, part) =>
      p.percussion || p.tab_only ? [] : (p.clef_changes ?? [])
        .filter((c) => (c.measure === m && c.tick > 0) || (c.measure === m + 1 && c.tick === 0))
        .map((c) => ({ part, clef: c.clef, onset: c.measure === m ? onsets.findIndex((o) => o >= c.tick) : -1 })),
    ).filter((c) => inView(c.part));
    const slotW = onsets.map((o, i) => {
      const next = i + 1 < onsets.length ? onsets[i + 1] : mlen;
      const clefRoom = clefs.some((c) => c.onset === i) ? SMALL_CLEF_W : 0;
      return Math.max(slotWeight(next - o) + (accCols[i] ? 3 + 10 * accCols[i] : 0) + clefRoom + graceW[i], lyricW[i] + graceW[i]);
    });
    prepared.push({ index: m, onsets, slotW, accCols, graceW, lanes, contentW: slotW.reduce((a, b) => a + b, 0), time: timeAt(score, m), clefs });
  }

  // Runs of empty measures become one block: only measures that are rests in every part, with nothing written in them
  // (no text, dynamics, lyrics, articulations, repeats, markers, chord symbols or spanners) and no signature change inside.
  const plainRest = (m: number) =>
    viewed.every((p) => {
      const me = p.measures[m];
      if (!me) return true;
      if (me.start_repeat || me.end_repeat || me.markers?.length || me.jump || me.rehearsal || me.frame) return false;
      return [me.events, ...(me.voices ?? [])].every((evs) => evs.every((e) => e.kind === "rest" && !e.text && !e.system_text && !e.expression && !e.dynamic && !e.lyrics?.length && !e.articulations?.length && !e.fermata && !e.breath));
    }) &&
    !(score.chords ?? []).some((c) => c.measure === m) &&
    !(score.diagrams ?? []).some((c) => c.measure === m) &&
    !(score.measure_lengths ?? []).some((c) => c.measure === m) &&
    !(score.barlines ?? []).some((c) => c.measure === m || c.measure === m - 1) &&
    !(score.tempo_changes ?? []).some((c) => !c.hidden && c.measure === m) &&
    !viewed.some((p) => (p.clef_changes ?? []).some((c) => c.measure === m || (c.measure === m + 1 && c.tick === 0))) &&
    // endings belong to the whole score, whichever staff holds them
    !score.parts.some((p, i) => (p.spanners ?? []).some((sp) => (inView(i) || sp.kind === "volta") && sp.start.measure <= m && m <= sp.end.measure));
  const REST_BLOCK_W = 90;
  const changesInstrument = (m: number) => viewed.some((p) => p.instrument_changes?.some((c) => c.measure === m));
  const blocks: Prepared[] = [];
  for (let i = 0; i < prepared.length; i++) {
    let j = i;
    if (opts.multiRests && plainRest(prepared[i].index)) {
      while (j + 1 < prepared.length && !changesInstrument(prepared[j + 1].index) && !breakAfter(prepared[j].index) && !score.parts[0]?.measures[prepared[j + 1].index]?.frame && plainRest(prepared[j + 1].index) && !hasTime(prepared[j + 1].index) && !isKeyChange(prepared[j + 1].index)) j++;
    }
    blocks.push(j > i ? { ...prepared[i], onsets: [0], slotW: [REST_BLOCK_W], accCols: [0], graceW: [0], lanes: [], clefs: [], contentW: REST_BLOCK_W, restSpan: j - i + 1 } : prepared[i]);
    i = j;
  }

  // Greedy line breaking.
  const usable = pageWidth - page.left - page.right;
  const lines: Prepared[][] = [];
  let cur: Prepared[] = [];
  let used = 0;
  const headerFor = (first: boolean, idx: number) => (first ? clefW + sysKeyW(idx) : changeW(idx)) + (hasTime(idx) ? timeW : 0);
  // A repeat sign at the start of a measure needs room before the first note.
  const extraL = (idx: number) => (score.parts[0].measures[idx]?.start_repeat ? 12 : 0);
  // room before the closing barline for the clefs of the next measure
  const extraR = (p: Prepared) => (p.clefs.some((c) => c.onset < 0) ? SMALL_CLEF_W : 0);
  for (const p of blocks) {
    const w = p.contentW + 22 + extraL(p.index) + extraR(p) + headerFor(cur.length === 0, p.index);
    // a frame goes between two systems
    if (cur.length > 0 && (used + w > usable || score.parts[0]?.measures[p.index]?.frame)) {
      lines.push(cur);
      cur = [];
      used = 0;
    }
    used += p.contentW + 22 + extraL(p.index) + headerFor(cur.length === 0, p.index);
    cur.push(p);
    // a system or page break closes the line (after a block of rests, the one of its last measure)
    if (breakAfter(p.index + (p.restSpan ?? 1) - 1)) {
      lines.push(cur);
      cur = [];
      used = 0;
    }
  }
  if (cur.length) lines.push(cur);

  const nParts = score.parts.length;
  // Lyrics hang below each staff, one line per verse, so the gap grows with the verses in use.
  const verses = viewed.reduce((a, p) => Math.max(a, ...p.measures.flatMap((m) => [m.events, ...(m.voices ?? [])]).flatMap((evs) => evs.flatMap((e) => (e.lyrics ?? []).map((y) => y.verse + 1)))), 0);
  const figLines = viewed.reduce((a, p) => Math.max(a, ...p.measures.flatMap((m) => [m.events, ...(m.voices ?? [])]).flatMap((evs) => evs.map((e) => (e.figures ? e.figures.split(/\s+/).length : 0)))), 0);
  const lyricGap = (verses ? verses * LYRIC_LINE + 4 + (viewed.some((p) => p.tab_only) ? TAB_LYRIC_DY : 0) : 0) + (figLines ? figLines * FIG_LINE + 2 : 0);
  const partGap = PART_GAP + lyricGap;
  // A part with a tuning also holds a tablature staff under its staff.
  const tabDy = STAFF_H + 56 + lyricGap;
  const extra = (p: { tuning?: number[]; percussion?: boolean; tab_only?: boolean }) => (p.tuning && !p.percussion && !p.tab_only ? tabDy - STAFF_H + tabHeight(p.tuning.length) : 0);
  /** Where every staff of a system goes (from its top) and how tall the system is; a staff left out takes no room
   *  and is placed on the one above it (or the first one shown), so that what spans the system still fits it. */
  const stack = (off?: boolean[]) => {
    const offsets: number[] = [];
    let y = 0;
    let last: number | undefined;
    score.parts.forEach((p, i) => {
      if (off?.[i]) return offsets.push(last ?? 0);
      if (last !== undefined) {
        const below = score.parts.findIndex((_, j) => j >= i && !off?.[j]);
        y += score.parts[below].joined ? JOINED_GAP + lyricGap : partGap;
      }
      offsets.push((last = y));
      y += STAFF_H + extra(p);
    });
    return { offsets, height: y };
  };
  /** The instruments that only rest in these measures, if the score hides them. */
  const outOfView = opts.only ? score.parts.map((_, i) => !inView(i)) : undefined;
  const emptyStaves = (line: Prepared[], first: boolean): boolean[] | undefined => {
    if (opts.only) return outOfView;
    if (!score.hide_empty || nParts < 2 || (first && !score.hide_in_first)) return undefined;
    const from = line[0].index;
    const to = line[line.length - 1].index + (line[line.length - 1].restSpan ?? 1) - 1;
    const quiet = (p: Score["parts"][number]) =>
      p.measures.slice(from, to + 1).every((m) => [m.events, ...(m.voices ?? [])].every((evs) => evs.every((e) => e.kind === "rest" && !e.text && !e.expression && !e.system_text && !e.dynamic && !e.lyrics?.length))) &&
      !(p.spanners ?? []).some((sp) => sp.kind !== "volta" && sp.start.measure <= to && sp.end.measure >= from) &&
      !(p.instrument_changes ?? []).some((c) => c.measure >= from && c.measure <= to);
    const off = instruments(score).flatMap((r) => r.map(() => r.every((i) => quiet(score.parts[i]))));
    // a system always shows something
    return off.some(Boolean) && !off.every(Boolean) ? off : undefined;
  };
  const systemH = stack(outOfView).height;
  const systems: LSystem[] = [];
  // rehearsal marks and system texts need a line of their own above the system
  const headed = score.parts.some((p) => p.measures.some((m) => m.rehearsal || [m.events, ...(m.voices ?? [])].some((evs) => evs.some((e) => e.system_text))));
  const sysGap = SYSTEM_GAP + (score.chords?.length ? CHORD_GAP : 0) + (score.diagrams?.length ? DIAGRAM_GAP : 0) + (headed ? 18 : 0) + lyricGap;
  let framed = 0;
  let used_height = score.diagrams?.length ? DIAGRAM_GAP : 0;
  lines.forEach((line, li) => {
    const boxed = score.parts[0]?.measures[line[0].index]?.frame;
    const frame = boxed && { measure: line[0].index, height: boxed.height, text: boxed.text };
    framed += frame?.height ?? 0;
    const off = emptyStaves(line, li === 0);
    const top = page.firstTop + used_height + framed;
    used_height += stack(off).height + sysGap;
    const headers = line.map((p, i) => headerFor(i === 0, p.index));
    const fixed = headers.reduce((a, b) => a + b, 0) + 22 * line.length + line.reduce((a, p) => a + extraL(p.index) + extraR(p), 0);
    const flex = line.reduce((a, p) => a + p.contentW, 0);
    let factor = (usable - fixed) / flex;
    if (li === lines.length - 1) factor = Math.min(factor, 1.35);
    let x = page.left;
    const measures: LMeasure[] = line.map((p, i) => {
      const width = headers[i] + 22 + extraL(p.index) + extraR(p) + p.contentW * factor;
      let sx = x + headers[i] + 11 + extraL(p.index);
      const slots = new Map<number, [number, number, number]>();
      p.onsets.forEach((o, k) => {
        const sw = p.slotW[k] * factor;
        slots.set(o, [sx, sw, k]);
        sx += sw;
      });
      const lanes = p.lanes.map((lane) => ({
        ...lane,
        events: lane.events.map((le) => {
          const [sxx, sw, k] = slots.get(le.ev.start)!;
          const pad = (p.accCols[k] ? 3 + 10 * p.accCols[k] : 4) + (p.clefs.some((c) => c.onset === k) ? SMALL_CLEF_W : 0);
          // grace notes sit right before the accidentals of their note
          let right = -(le.accCols ? 3 + 10 * le.accCols : 2);
          const arpDx = le.ev.arpeggio ? right - 5 : undefined;
          if (arpDx !== undefined) right -= ARP_W;
          const graces = [...le.graces].reverse().map((g) => {
            const dx = right - GRACE_W + 2;
            right -= GRACE_W + (g.accs.length ? GRACE_ACC_W : 0);
            return { ...g, dx };
          }).reverse();
          return { ...le, graces, arpDx, slotX: sxx, slotW: sw, x: sxx + pad + p.graceW[k] };
        }),
      }));
      applyVoiceOffsets(lanes, score.parts.map((q) => q.percussion));
      const lm: LMeasure = {
        index: p.index,
        x,
        width,
        firstInSystem: i === 0,
        showTime: hasTime(p.index),
        showKey: i > 0 && isKeyChange(p.index),
        restSpan: p.restSpan,
        time: p.time,
        headerW: headers[i],
        lanes: off ? lanes.filter((l) => !off[l.part]) : lanes,
        clefs: p.clefs.filter((c) => !off?.[c.part]).map((c) => ({ part: c.part, clef: c.clef, x: c.onset < 0 ? x + width - SMALL_CLEF_W - 1 : slots.get(p.onsets[c.onset])![0] })),
      };
      x += width;
      return lm;
    });
    const last = line[line.length - 1];
    systems.push({ top, measures, off, frame, pageBreak: breakAfter(last.index + (last.restSpan ?? 1) - 1) === "page" });
  });

  const height = page.firstTop + (lines.length ? used_height : systemH + sysGap) + framed;
  return {
    width: pageWidth,
    height,
    systems,
    top: page.firstTop,
    left: page.left,
    right: page.right,
    only: opts.only,
    staffTops: (s) => stack(s.off).offsets.map((y) => s.top + y),
    tabDy,
  };
}
