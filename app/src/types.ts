export const PPQ = 480;

export interface Pitch {
  step: number; // 0=C .. 6=B
  alter: number;
  octave: number;
}

export interface Tuplet {
  actual: number;
  normal: number;
  /** First tick of the group; identifies it inside the measure. */
  start: number;
}

export const DYNAMICS = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp", "sf", "sfz", "rfz"] as const;
export type ArticKind = "staccato" | "staccatissimo" | "tenuto" | "accent" | "marcato" | "portato" | "mordent" | "shorttrill" | "turn" | "invertedturn";

export type Lyric = { verse: number; text: string; syllabic: "single" | "begin" | "middle" | "end"; extend_to?: { measure: number; tick: number } };
/** Name of an arpeggio, tremolo or glissando in the `toggle_effect` command. */
export type EffectKind = "arpeggio" | "arpeggioup" | "arpeggiodown" | "tremolo1" | "tremolo2" | "tremolo3" | "pair1" | "pair2" | "pair3" | "gliss" | "glisswavy";

/** Strokes of the two-note tremolo `a` and `b` form, if they still can (as in `nova_core::effects::pair`). */
export const tremoloPair = (a: EventData | undefined, b: EventData | undefined): number | null => {
  if (!a || !b || a.kind !== "note" || b.kind !== "note" || a.tuplet || b.tuplet || !a.tremolo || !("pair" in a.tremolo)) return null;
  const doubled = 2 * a.ticks;
  // a value that exists: plain, dotted or double dotted, up to the breve
  const valid = [30, 60, 120, 240, 480, 960, 1920, 3840].some((v) => doubled === v || doubled === v * 1.5 || doubled === v * 1.75);
  return a.ticks === b.ticks && b.start === a.start + a.ticks && valid && doubled <= 3840 ? a.tremolo.pair : null;
};

/** A small note before a note; `ticks` is its written value. */
export interface Grace {
  pitches: Pitch[];
  ticks: number;
  /** Crossed stem (acciaccatura). */
  slash?: boolean;
  /** Slurred to the main note. */
  slur?: boolean;
}
export type GraceKind = "acciaccatura" | "appoggiatura" | "grace4" | "grace16" | "grace32";
export type FermataKind = "normal" | "short" | "long";
export type BreathKind = "comma" | "caesura";
/** Name of a fermata or breath mark in the `toggle_hold` command. */
export type HoldKind = "normal" | "angled" | "square" | "comma" | "caesura";
/** Guitar technique on a tablature note: hammer-on or pull-off, slide towards the next note, or a bend of this many semitones. */
export type Tech = "hammer" | "slide" | { bend: number };
/** Shape of a bend: up (not stored), up and back, bent before striking, and that one let go. */
export type BendShape = "release" | "prebend" | "prerelease";
/** What a guitarist does to the notes besides `tech` (`nova_core::guitar::GuitarFx`). */
export interface GuitarFx {
  bend?: "release" | "prebend" | "prebendrelease";
  vibrato?: boolean;
  palm_mute?: boolean;
  let_ring?: boolean;
  dead?: boolean;
  harmonic?: boolean;
}
/** Name of a technique in the `toggle_guitar` command. */
export type GuitarKind = BendShape | "vibrato" | "palmmute" | "letring" | "dead" | "harmonic";
export type EventData = { start: number; ticks: number; guitar?: GuitarFx; tuplet?: Tuplet; dynamic?: string; articulations?: ArticKind[]; lyrics?: Lyric[]; text?: string; strings?: number[]; fingers?: string[]; figures?: string; tech?: Tech; fermata?: FermataKind; breath?: BreathKind; grace?: Grace[]; arpeggio?: "normal" | "up" | "down"; tremolo?: { single: number } | { pair: number }; gliss?: "straight" | "wavy"; stem?: StemDir; beam?: BeamMode; system_text?: string; expression?: string;
  /** Elements of the event drawn differently from usual. */
  adjust?: (Adjust & { of: AdjustTarget })[]; /** The same, in the part of its instrument. */ part_adjust?: (Adjust & { of: AdjustTarget })[]; /** Set by `displayScore` on tablature parts: the sounding MIDI pitches (the drawn ones are shifted). */ snd?: number[]; /** Written on the staff above (-1) or below (1) of its instrument. */ cross?: number } & (
  | { kind: "note"; pitches: Pitch[]; tie: boolean }
  | { kind: "rest" }
);

export interface Measure {
  /** Voice 1. */
  events: EventData[];
  /** Voices 2-4; an empty list means the voice has no content in this measure. */
  voices?: EventData[][];
  start_repeat?: boolean;
  /** Times the section is played (0/undefined = no repeat sign at the end). */
  end_repeat?: number;
  /** Segno, coda, "To Coda" and fine marks of the measure. */
  markers?: Marker[];
  /** Jump taken at the end of the measure. */
  jump?: Jump;
  rehearsal?: string;
  rehearsal_adjust?: Adjust;
  /** The same two things in the part of this staff's instrument. */
  part_rehearsal_adjust?: Adjust;
  part_break?: LayoutBreak;
  frame?: Frame;
  layout_break?: LayoutBreak;
}

export type Marker = "Segno" | "Coda" | "ToCoda" | "Fine";
export type Jump = "Dc" | "DcAlFine" | "DcAlCoda" | "Ds" | "DsAlFine" | "DsAlCoda";
export const JUMP_TEXT: Record<Jump, string> = {
  Dc: "D.C.",
  DcAlFine: "D.C. al Fine",
  DcAlCoda: "D.C. al Coda",
  Ds: "D.S.",
  DsAlFine: "D.S. al Fine",
  DsAlCoda: "D.S. al Coda",
};

export const MAX_VOICES = 4;

/** Written duration: tuplet events sound shorter than they are notated. */
export const notatedTicks = (e: { ticks: number; tuplet?: Tuplet }): number => {
  if (!e.tuplet) return e.ticks;
  const { actual: a, normal: n } = e.tuplet;
  if ((e.ticks * a) % n === 0) return (e.ticks * a) / n;
  // ratios that do not divide 480 evenly (7:4): the standard value that sounds within a tick of it
  for (let v = 3840; v >= 30; v /= 2) {
    for (const c of v / 2 >= 30 ? [v, v + v / 2] : [v]) if (Math.abs(c * n - e.ticks * a) <= a) return c;
  }
  return Math.round((e.ticks * a) / n);
};

/** Events of a voice (0-based) in a measure, or null if the voice is absent. */
export const voiceEvents = (m: Measure, v: number): EventData[] | null =>
  v === 0 ? m.events : m.voices?.[v - 1]?.length ? m.voices[v - 1] : null;

export const voiceCount = (m: Measure): number => {
  let last = -1;
  (m.voices ?? []).forEach((v, i) => {
    if (v.length) last = i;
  });
  return last + 2;
};

export type SpannerKind = "slur" | "crescendo" | "decrescendo" | "ottava8va" | "ottava8vb" | "ottava15ma" | "ottava15mb" | "pedal" | "trill" | "volta" | "ritardando" | "accelerando";
export type StemDir = "up" | "down";
export type LayoutBreak = "system" | "page";
/** The page of a score, in hundredths of a millimetre. */
export interface PageSetup { width: number; height: number; left: number; right: number; top: number; bottom: number; space: number }
export type BeamMode = "begin" | "mid" | "none";
export type TextKind = "staff" | "system" | "expression";
export type Numbering = "all" | "system" | "five" | "ten" | "hidden";

/** Octaves between sounding and written pitch under an octave line (8va = +1, 15mb = -2). */
export const ottavaOctaves = (k: SpannerKind): number => (k === "ottava8va" ? 1 : k === "ottava8vb" ? -1 : k === "ottava15ma" ? 2 : k === "ottava15mb" ? -2 : 0);

/** A point in time: measure and tick inside it (the tick may equal the measure length). */
export interface SpPos {
  measure: number;
  tick: number;
}

/** Moved, reshaped, hidden or coloured by hand; distances in tenths of a staff space, `y` downwards. */
export interface Adjust {
  x?: number;
  y?: number;
  /** Lines and slurs: the right end, on top of `x`, `y`. */
  x2?: number;
  y2?: number;
  /** Slurs: how much higher the curve is. */
  bulge?: number;
  hidden?: boolean;
  color?: [number, number, number];
  /** Texts: size in points (0 or absent: that of the style), bold and italic. */
  size?: number;
  bold?: boolean;
  italic?: boolean;
}
export type StyleKind = "title" | "subtitle" | "composer" | "lyricist" | "staff" | "system" | "expression" | "rehearsal" | "chord" | "frame" | "header" | "footer";
export interface TextStyle {
  face?: string;
  size?: number;
  bold?: boolean;
  italic?: boolean;
}
/** Left, centre and right of the top and bottom of the pages; with `$p`, `$n`, `$C`… (see `textStyle.ts`). */
export interface HeaderFooter {
  header: [string, string, string];
  footer: [string, string, string];
  header_first?: boolean;
  no_footer_first?: boolean;
}
/** A text box before a measure; the height is in tenths of a staff space. */
export interface Frame {
  height: number;
  text?: string;
}
export type AdjustTarget = "note" | "dynamic" | "text" | "expression" | "system";
/** What to change; `color: []` goes back to the usual one. */
export interface AdjustPatch extends Omit<Adjust, "color"> {
  color?: [number, number, number] | [];
  /** Add the distances to the ones already there. */
  relative?: boolean;
  reset?: boolean;
}

/** A slur between two notes of a voice, or a hairpin over a stretch of time. */
export interface Spanner {
  adjust?: Adjust;
  part_adjust?: Adjust;
  kind: SpannerKind;
  voice: number;
  start: SpPos;
  end: SpPos;
  /** Volta: bit n-1 set = played on pass n. */
  endings?: number;
}

/** What the part of an instrument has of its own (see `nova-core/src/page.rs`). */
export interface PartLayout {
  name?: string;
  page?: PageSetup;
  no_multi_rests?: boolean;
  /** Kept as they are: whether the part came in a MuseScore file, and its style. */
  kept?: boolean;
  style?: string;
}

export interface Part {
  /** First staff of an instrument: its part. */
  excerpt?: PartLayout;
  name: string;
  clef: ClefKind;
  /** Clef changes after the initial `clef`, sorted by position. */
  clef_changes?: ClefChange[];
  /** Other instruments the player takes later on, sorted by measure. */
  instrument_changes?: InstrumentChange[];
  /** The first staff of a family of instruments, and how it is bracketed; later staves of it have `in_group`. */
  group?: Group;
  in_group?: boolean;
  /** This staff belongs to the same instrument as the part before it. */
  joined?: boolean;
  program: number;
  volume: number;
  /** MIDI pan (64 in the middle) and sends to reverb and chorus; left out when they are the usual ones. */
  pan?: number;
  reverb?: number;
  chorus?: number;
  muted: boolean;
  solo: boolean;
  percussion: boolean;
  /** Transposing instrument: sounding = written + interval. Notes are stored at sounding pitch. */
  transpose?: Transpose;
  /** Tablature: open strings (sounding MIDI pitch) of the instrument; a tab staff is drawn under the staff. */
  tuning?: number[];
  /** Fret of the capo: what is written sounds that much higher. */
  capo?: number;
  /** With a tuning: only the tablature is drawn (no standard staff). */
  tab_only?: boolean;
  /** Drawn in white mensural notation. */
  mensural?: boolean;
  /** Own key signature (concert key): the part does not follow the key of the score. */
  key?: PartKey;
  spanners?: Spanner[];
  measures: Measure[];
}

export interface Transpose {
  diatonic: number;
  chromatic: number;
}

const SEMI = [0, 2, 4, 5, 7, 9, 11];
const SPELL_SHARP: [number, number][] = [[0, 0], [0, 1], [1, 0], [1, 1], [2, 0], [3, 0], [3, 1], [4, 0], [4, 1], [5, 0], [5, 1], [6, 0]];
const SPELL_FLAT: [number, number][] = [[0, 0], [1, -1], [1, 0], [2, -1], [2, 0], [3, 0], [4, -1], [4, 0], [5, -1], [5, 0], [6, -1], [6, 0]];

/** Move a pitch by `sign` times the interval (mirror of `Transpose::shift` in nova-core). */
const shiftPitch = (p: Pitch, t: Transpose, sign: number): Pitch => {
  const total = p.octave * 7 + p.step + sign * t.diatonic;
  const octave = Math.floor(total / 7);
  const step = ((total % 7) + 7) % 7;
  const target = pitchMidi(p) + sign * t.chromatic;
  const alter = target - ((octave + 1) * 12 + SEMI[step]);
  if (Math.abs(alter) > 2) {
    const [st, al] = (alter < 0 ? SPELL_FLAT : SPELL_SHARP)[((target % 12) + 12) % 12];
    return { step: st, alter: al, octave: Math.floor(target / 12) - 1 };
  }
  return { step, alter, octave };
};

/** Pitch as the player reads it, from the sounding one. */
export const writtenPitch = (p: Pitch, t?: Transpose): Pitch => (t ? shiftPitch(p, t, -1) : p);
/** Sounding pitch of a written one. */
export const soundingPitch = (p: Pitch, t?: Transpose): Pitch => (t ? shiftPitch(p, t, 1) : p);

/** Key signature a transposing instrument reads for a sounding major key. */
export const writtenFifths = (fifths: number, t?: Transpose): number => {
  if (!t) return fifths;
  const BASE = [0, 2, 4, -1, 1, 3, 5];
  const tonic: Pitch = { step: (((fifths * 4) % 7) + 7) % 7, alter: Math.floor((fifths + 1) / 7), octave: 4 };
  const w = writtenPitch(tonic, t);
  let out = BASE[w.step] + 7 * w.alter;
  while (out > 7) out -= 12;
  while (out < -7) out += 12;
  return out;
};

/** Key signature of a part that has its own (concert key); the part does not follow the score's. */
export interface PartKey {
  fifths: number;
  changes?: { measure: number; fifths: number }[];
}

export interface TimeSig {
  num: number;
  den: number;
}

export interface Score {
  title: string;
  composer: string;
  subtitle?: string;
  lyricist?: string;
  copyright?: string;
  text_styles?: Partial<Record<StyleKind, TextStyle>>;
  header_footer?: HeaderFooter;
  /** Transposing instruments shown as they sound; instruments that only rest left out of a system (also the first). */
  concert_pitch?: boolean;
  hide_empty?: boolean;
  hide_in_first?: boolean;
  /** Initial time signature. */
  time: TimeSig;
  /** Later changes (measure is 0-based); each applies until the next one. */
  time_changes?: { measure: number; time: TimeSig }[];
  /** Tempo changes after the initial `tempo`, sorted by position. */
  tempo_changes?: TempoChange[];
  /** Where the swing changes, sorted by position; straight until the first one. */
  swing?: Swing[];
  /** Measures with a length of their own (pick-up and irregular bars). */
  measure_lengths?: { measure: number; ticks: number }[];
  /** Special barlines at the end of a measure. */
  barlines?: { measure: number; kind: BarlineKind }[];
  /** Initial key (sharps positive, flats negative). */
  fifths: number;
  /** Later key changes (concert key, measure 0-based); each applies until the next one. */
  key_changes?: { measure: number; fifths: number }[];
  tempo: number;
  parts: Part[];
  /** Chord symbols above the first staff; each lasts until the next one. */
  chords?: ChordMark[];
  /** Guitar chord diagrams above the first staff. */
  diagrams?: FretDiagram[];
  numbering?: Numbering;
  page?: PageSetup;
}

/** Fretboard diagram: one fret per string from the lowest (-1 muted, 0 open); `base` is the first fret drawn. */
export interface FretDiagram {
  measure: number;
  tick: number;
  frets: number[];
  base?: number;
  barre?: { fret: number; from: number; to: number };
}

export interface ChordMark {
  measure: number;
  tick: number;
  /** Pitch class of the root (0 = C). */
  root: number;
  quality: "major" | "minor" | "dominant7" | "major7" | "minor7" | "dim" | "dim7";
  /** Pitch class of the bass (equal to `root` without inversion). */
  bass: number;
  /** Written by hand or read from a file: "Actualizar acordes" keeps it. */
  manual?: boolean;
  /** Spelling of root and bass as they sound, on the line of fifths (C = 14, B♭ = 12); without it, by the key. */
  spelling?: [number, number];
}

const CHORD_SUFFIX: Record<ChordMark["quality"], string> = { major: "", minor: "m", dominant7: "7", major7: "maj7", minor7: "m7", dim: "dim", dim7: "dim7" };
const SHARP_NAMES = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
const FLAT_NAMES = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"];

/** Chord symbol text (sharps or flats according to the key signature). */
/** Chord symbol text. Stored chords are at concert pitch; with `tr` (the first staff transposes) it is the written name. */
export const chordName = (c: ChordMark, fifths: number, tr?: Transpose): string => {
  const names = writtenFifths(fifths, tr) >= 0 ? SHARP_NAMES : FLAT_NAMES;
  // what a transposing player reads is the interval away, in semitones and along the line of fifths
  const steps = tr ? 7 * tr.chromatic - 12 * tr.diatonic : 0;
  const mod = (n: number, m: number) => ((n % m) + m) % m;
  const name = (sounding: number, i: 0 | 1) => {
    let tpc = c.spelling?.[i];
    if (tpc === undefined || mod((tpc - 14) * 7, 12) !== sounding) return names[mod(sounding - (tr?.chromatic ?? 0), 12)];
    for (tpc -= steps; tpc > 33; ) tpc -= 12;
    while (tpc < -1) tpc += 12;
    return "FCGDAEB"[mod(tpc + 1, 7)] + ["♭♭", "♭", "", "♯", "♯♯"][Math.floor((tpc + 1) / 7)];
  };
  return name(c.root, 0) + CHORD_SUFFIX[c.quality] + (c.bass !== c.root ? "/" + name(c.bass, 1) : "");
};

export interface Cursor {
  part: number;
  voice: number;
  m: number;
  start: number;
}

/** What the part of the instrument on `staves` is called. */
export const partName = (s: Score, staves: number[]): string => s.parts[staves[0]].excerpt?.name ?? s.parts[staves[0]].name;

/**
 * The score as the part of one instrument reads it: the same music, with the adjustments, breaks, page and name of the
 * part in place of those of the full score. Lay it out with `only: staves`; every index stays the same.
 */
export const partView = (s: Score, staves: number[]): Score => {
  const head = s.parts[staves[0]];
  const name = partName(s, staves);
  const events = (list: EventData[]) => list.map((e) => ({ ...e, adjust: e.part_adjust }));
  const parts = s.parts.map((p, i) => {
    const own = staves.includes(i);
    return {
      ...p,
      name: i === staves[0] ? name : p.name,
      // the endings are drawn in every part, whichever staff holds them
      spanners: p.spanners?.map((x) => (own || x.kind === "volta" ? { ...x, adjust: x.part_adjust } : x)),
      measures: p.measures.map((m, k) => ({
        ...m,
        layout_break: head.measures[k]?.part_break,
        rehearsal_adjust: head.measures[k]?.part_rehearsal_adjust,
        ...(own ? { events: events(m.events), voices: m.voices?.map(events) } : {}),
      })),
    };
  });
  // a system text is for everybody, wherever it was written
  s.parts.forEach((p, i) => {
    if (staves.includes(i)) return;
    p.measures.forEach((m, k) => {
      for (const from of [m.events, ...(m.voices ?? [])].flat()) {
        if (!from.system_text) continue;
        const list = parts[staves[0]].measures[k]?.events;
        const at = list ? list.filter((e) => e.start <= from.start).length - 1 : -1;
        if (at >= 0 && !list![at].system_text) list![at] = { ...list![at], system_text: from.system_text };
      }
    });
  });
  return { ...s, concert_pitch: false, hide_empty: false, page: head.excerpt?.page ?? s.page, title: `${s.title} — ${name}`, parts };
};

/** The staves (part indices) of every instrument, in order. */
/** What is written over a part: its instrument's name and, if there is one, the capo. */
export const partLabel = (part: Part, measure: number): string => (changeAt(part, measure)?.name ?? part.name) + (part.capo ? ` · Cejilla en el traste ${part.capo}` : "");

export const instruments = (s: Pick<Score, "parts">): number[][] => {
  const out: number[][] = [];
  s.parts.forEach((p, i) => (p.joined && out.length ? out[out.length - 1].push(i) : out.push([i])));
  return out;
};

/** Key signature (concert) in force at measure `m`. */
export const keyAt = (s: Score, m: number): number => {
  let f = s.fifths;
  for (const c of s.key_changes ?? []) if (c.measure <= m) f = c.fifths;
  return f;
};

/** Another instrument the player of a part takes from a measure on. */
export interface InstrumentChange {
  measure: number;
  name: string;
  program: number;
  transpose?: Transpose;
}
type Player = { name?: string; program?: number; transpose?: Transpose; instrument_changes?: InstrumentChange[] };

/** The instrument change in force at measure `m`, if any. */
export const changeAt = (p: Player, m: number): InstrumentChange | undefined => {
  let found: InstrumentChange | undefined;
  for (const c of p.instrument_changes ?? []) if (c.measure <= m) found = c;
  return found;
};
export const programAt = (p: { program: number; instrument_changes?: InstrumentChange[] }, m: number): number => changeAt(p, m)?.program ?? p.program;

/** The transposition a part is read with at measure `m`: none when the score is shown in concert pitch. */
export const transposeAt = (s: { concert_pitch?: boolean }, p: Player, m: number): Transpose | undefined => {
  if (s.concert_pitch) return undefined;
  const change = changeAt(p, m);
  return change ? change.transpose : p.transpose;
};

/** Key signature a part reads at measure `m` (a transposing instrument reads its own). */
export const partKeyAt = (s: Score, p: Player & { key?: PartKey }, m: number): number => {
  const k = p.key;
  const concert = k ? ([...(k.changes ?? [])].reverse().find((c) => c.measure <= m)?.fifths ?? k.fifths) : keyAt(s, m);
  return writtenFifths(concert, transposeAt(s, p, m));
};

/** Time signature in force at measure `m`. */
export const timeAt = (s: Score, m: number): TimeSig => {
  let t = s.time;
  for (const c of s.time_changes ?? []) if (c.measure <= m) t = c.time;
  return t;
};

/** Octave shift in force for an event of a part (sum over the octave lines that cover it). */
export const ottavaShiftAt = (p: Part, measure: number, tick: number): number => {
  let k = 0;
  for (const sp of p.spanners ?? []) {
    const o = ottavaOctaves(sp.kind);
    if (o === 0) continue;
    const key = measure * 100000 + tick;
    if (key >= sp.start.measure * 100000 + sp.start.tick && key < sp.end.measure * 100000 + sp.end.tick) k += o;
  }
  return k;
};

/**
 * The score as it is drawn: notes under an octave line are written one or two octaves away from
 * where they sound. Editing keeps working on the real (sounding) score.
 */
export const displayScore = (s: Score): Score => {
  const hasOttava = (p: Part) => (p.spanners ?? []).some((x) => ottavaOctaves(x.kind) !== 0);
  const reads = (p: Part) => (!s.concert_pitch && (!!p.transpose || !!p.instrument_changes?.length)) || !!p.tuning;
  if (!s.parts.some((p) => hasOttava(p) || reads(p))) return s;
  return {
    ...s,
    parts: s.parts.map((p) => {
      if (!hasOttava(p) && !reads(p)) return p;
      const shifted = (evs: EventData[], mi: number): EventData[] =>
        evs.map((e) => {
          if (e.kind !== "note") return e;
          const k = ottavaShiftAt(p, mi, e.start);
          const snd = p.tuning ? e.pitches.map(pitchMidi) : undefined;
          const drawn = (q: Pitch) => {
            const w = writtenPitch(q, transposeAt(s, p, mi));
            return k ? { ...w, octave: w.octave - k } : w;
          };
          return { ...e, snd, pitches: e.pitches.map(drawn), ...(e.grace ? { grace: e.grace.map((x) => ({ ...x, pitches: x.pitches.map(drawn) })) } : {}) };
        });
      return {
        ...p,
        measures: p.measures.map((m, mi) => ({ ...m, events: shifted(m.events, mi), voices: m.voices?.map((v) => shifted(v, mi)) })),
      };
    }),
  };
};

/** The tempo from a position until the next change (quarter notes per minute). */
export interface TempoChange {
  measure: number;
  tick: number;
  bpm: number;
  /** It sounds but no mark is printed. */
  hidden?: boolean;
}

/** Position of the tempo mark in force at a position (the start of the piece when there is no change before it). */
export const tempoMarkAt = (s: Score, m: number, tick: number): TempoChange =>
  [...(s.tempo_changes ?? [])].reverse().find((c) => c.measure < m || (c.measure === m && c.tick <= tick)) ?? { measure: 0, tick: 0, bpm: s.tempo };

export type ClefKind = "treble" | "bass" | "alto" | "tenor";

export interface ClefChange {
  measure: number;
  tick: number;
  clef: ClefKind;
}

/** Clef of a part in force at a position. */
export const clefAt = (p: { clef: ClefKind; clef_changes?: ClefChange[] }, m: number, tick: number): ClefKind =>
  [...(p.clef_changes ?? [])].reverse().find((c) => c.measure < m || (c.measure === m && c.tick <= tick))?.clef ?? p.clef;

export type BarlineKind = "double" | "final" | "dashed" | "dotted";

/** True when the first measure is a pick-up bar: shorter than its time signature. */
export const hasPickup = (s: Score): boolean => measureLen(s, 0) < (s.time.num * PPQ * 4) / s.time.den;

/** Number shown for measure `m` (0-based): the pick-up bar has none and does not count. */
export const measureNumber = (s: Score, m: number): number | null => (hasPickup(s) ? (m === 0 ? null : m) : m + 1);

/** Swing from a position on: notes of `unit` ticks swing (0: straight), the first of each pair taking `ratio` %. */
export interface Swing {
  measure: number;
  tick: number;
  unit: number;
  ratio: number;
}

export const swingAt = (s: Score, m: number): { unit: number; ratio: number } => [...(s.swing ?? [])].reverse().find((c) => c.measure < m || (c.measure === m && c.tick === 0)) ?? { unit: 0, ratio: 60 };

export const measureLen = (s: Score, m: number): number => {
  const own = s.measure_lengths?.find((c) => c.measure === m);
  if (own) return own.ticks;
  const t = timeAt(s, m);
  return (t.num * PPQ * 4) / t.den;
};

/** Absolute start tick of each of the first `n` measures. */
export const measureStarts = (s: Score, n: number): number[] => {
  const out: number[] = [];
  let pos = 0;
  for (let m = 0; m < n; m++) {
    out.push(pos);
    pos += measureLen(s, m);
  }
  return out;
};

export const pitchMidi = (p: Pitch) =>
  (p.octave + 1) * 12 + [0, 2, 4, 5, 7, 9, 11][p.step] + p.alter;

/** Notes under a melisma line: `m:start` -> [verse, is the last covered note]; `origins` holds `m:start:verse` of syllables with a line. */
export interface LyricCovers {
  covered: Map<string, [number, boolean][]>;
  origins: Set<string>;
}

const coverCache = new WeakMap<Score, Map<string, LyricCovers>>();

export const lyricCovers = (score: Score, part: number, voice: number): LyricCovers => {
  let perScore = coverCache.get(score);
  if (!perScore) coverCache.set(score, (perScore = new Map()));
  const key = `${part}:${voice}`;
  const hit = perScore.get(key);
  if (hit) return hit;
  const out: LyricCovers = { covered: new Map(), origins: new Set() };
  const all = score.parts[part].measures.flatMap((m, mi) => (voiceEvents(m, voice) ?? []).map((e) => ({ mi, e })));
  all.forEach(({ mi, e }, i) => {
    for (const l of e.lyrics ?? []) {
      const end = l.extend_to;
      if (!end) continue;
      let last: string | null = null;
      for (const { mi: m2, e: e2 } of all.slice(i + 1)) {
        if (m2 > end.measure || (m2 === end.measure && e2.start >= end.tick)) break;
        if (e2.kind !== "note") continue;
        last = `${m2}:${e2.start}`;
        out.covered.set(last, [...(out.covered.get(last) ?? []), [l.verse, false]]);
      }
      if (last) {
        out.origins.add(`${mi}:${e.start}:${l.verse}`);
        const list = out.covered.get(last)!;
        for (let k = list.length - 1; k >= 0; k--) {
          if (list[k][0] === l.verse) {
            list[k] = [l.verse, true];
            break;
          }
        }
      }
    }
  });
  perScore.set(key, out);
  return out;
};

/** The letter a new rehearsal mark of this measure would take: A, B... Z, AA... (as `Score::next_rehearsal`). */
export function nextRehearsal(score: Score, measure: number): string {
  const before = score.parts[0]?.measures.slice(0, measure).filter((m) => m.rehearsal).length ?? 0;
  return String.fromCharCode(65 + (before % 26)).repeat(Math.floor(before / 26) + 1);
}

/** Whether the number of a measure is printed. */
export function showsNumber(numbering: Numbering | undefined, number: number, firstInSystem: boolean): boolean {
  if (numbering === "hidden") return false;
  if (numbering === "system") return firstInSystem && number > 1;
  if (numbering === "five" || numbering === "ten") return number > 0 && number % (numbering === "five" ? 5 : 10) === 0;
  return true;
}

export type GroupKind = "bracket" | "brace" | "square";
export interface Group {
  kind: GroupKind;
  /** Barlines run through all the staves of the group. */
  barlines?: boolean;
}

/** Families of instruments, as lists of staves. */
export const families = (s: Pick<Score, "parts">): { staves: number[]; group: Group }[] => {
  const out: { staves: number[]; group: Group }[] = [];
  let open = false;
  s.parts.forEach((p, i) => {
    if (p.group) out.push({ staves: [i], group: p.group });
    else if (p.in_group && open) out[out.length - 1].staves.push(i);
    open = !!p.group || (!!p.in_group && open);
  });
  return out;
};
