/** What sounds and when: the passage being played, its metronome beats and its count-in. No audio here, so
 *  `tests/transport.test.ts` can run it with plain Node. */
import type { Playback } from "./api";
import { clock } from "./tempo.ts";
import { measureLen, timeAt, type Part, type Score, type TimeSig } from "./types.ts";

export interface Ev {
  /** Seconds from the start of the passage. */
  at: number;
  on: boolean;
  ch: number;
  midi: number;
  vel: number;
  /** Instead of a note: another sound for the channel, or a sustain pedal value (0-127). */
  program?: number;
  pedal?: number;
  /** Pitch wheel position (14 bits, 8192 at rest). */
  wheel?: number;
  /** Semitones the pitch wheel reaches either way. */
  range?: number;
}

/** Semitones of the wheel on the channels that bend (`nova_core::guitar::BEND_RANGE`). */
export const BEND_RANGE = 12;
export const wheelValue = (cents: number) => Math.max(0, Math.min(16383, 8192 + Math.trunc((cents * 8192) / (BEND_RANGE * 100))));

/** The MIDI messages of an event, as a device takes them. */
export function messages(e: Ev): number[][] {
  if (e.program !== undefined) return [[0xc0 | e.ch, e.program]];
  if (e.pedal !== undefined) return [[0xb0 | e.ch, 64, e.pedal]];
  if (e.wheel !== undefined) return [[0xe0 | e.ch, e.wheel & 127, e.wheel >> 7]];
  // registered parameter 0: how far the wheel reaches
  if (e.range !== undefined) return [[101, 0], [100, 0], [6, e.range], [38, 0]].map(([c, v]) => [0xb0 | e.ch, c, v]);
  return [[(e.on ? 0x90 : 0x80) | e.ch, e.midi, e.vel]];
}

export interface Click {
  /** Seconds from the start of the passage; negative during the count-in. */
  at: number;
  /** First beat of a measure. */
  accent: boolean;
  /** Part of the count-in: heard even with the metronome off. */
  count?: boolean;
}

export interface Plan {
  events: Ev[];
  clicks: Click[];
  /** Position to highlight from each moment on. */
  timeline: { at: number; key: string }[];
  /** Seconds the count-in takes before the passage. */
  countIn: number;
  /** Seconds of the passage, to the end of its last measure. */
  length: number;
  /** Seconds until the last note is released. */
  tail: number;
}

export interface PassageOptions {
  /** First measure to play. */
  from: number;
  /** Last measure to play; the end of the piece without it. */
  to?: number;
  /** Percentage of the written tempo. */
  speed: number;
  countIn: boolean;
}

const PPQ = 480;

/** The controllers of a part in the mixer, all of them every time: a channel keeps what the last score left on it. */
export const mixer = (p: Part): [controller: number, value: number][] => [[7, p.volume], [10, p.pan ?? 64], [91, p.reverb ?? 0], [93, p.chorus ?? 0]];

/** Ticks of one beat: the denominator's note, or three eighths in compound time. */
export const beatTicks = (t: TimeSig) => (t.den === 8 && t.num >= 6 && t.num % 3 === 0 ? (PPQ * 3) / 2 : (PPQ * 4) / t.den);

/** The beats of a measure: ticks from its start, and which one is the downbeat. A pick-up bar has the last ones. */
export function beats(score: Score, m: number): { tick: number; accent: boolean }[] {
  const time = timeAt(score, m);
  const full = (time.num * PPQ * 4) / time.den;
  const len = measureLen(score, m);
  const lead = m === 0 && len < full ? full - len : 0;
  const out: { tick: number; accent: boolean }[] = [];
  for (let pos = 0; pos < len + lead; pos += beatTicks(time)) if (pos >= lead) out.push({ tick: pos - lead, accent: pos === 0 });
  return out;
}

export function plan(score: Score, { sounds, channels, pedals, bends = [], programs = [], order, tempos }: Playback, { from, to, speed, countIn }: PassageOptions): Plan {
  // Playing time: measures in the unfolded order (repeats and voltas), each as long as it is.
  const offsets: number[] = [];
  let acc = 0;
  for (const mi of order) {
    offsets.push(acc);
    acc += measureLen(score, mi);
  }
  const first = Math.max(0, order.indexOf(from));
  let last = order.length - 1;
  if (to !== undefined) {
    const found = order.indexOf(to, first);
    if (found >= 0) last = found;
  }
  const base = offsets[first] ?? 0;
  const end = last >= first ? offsets[last] + measureLen(score, order[last]) : base;
  const time = clock(tempos);
  const rate = Math.max(1, speed) / 100;
  /** Seconds from the start of the passage to a tick of playing time. */
  const sec = (tick: number) => (time(tick) - time(base)) / rate;
  const length = sec(end);

  const events: Ev[] = [];
  const control = (at: number, ch: number, what: { program?: number; pedal?: number; wheel?: number; range?: number }) => events.push({ at, on: false, ch, midi: 0, vel: 0, ...what });
  // another instrument: the one in force at the start first, the later ones when they come
  score.parts.forEach((p, i) => {
    if (!p.percussion) control(0, channels[i], { program: p.program });
  });
  for (const p of programs) if (p.at < end) control(p.at <= base ? 0 : sec(p.at), p.channel, { program: p.program });

  // Bends: the range of the wheel first, and the wheel at rest before anything sounds and when all is over.
  const bent = new Set(bends.map((b) => b.channel));
  for (const ch of bent) {
    control(0, ch, { range: BEND_RANGE });
    control(0, ch, { wheel: wheelValue(0) });
  }
  for (const b of bends) if (b.at >= base && b.at < end) control(sec(b.at), b.channel, { wheel: wheelValue(b.cents) });

  let tail = 0;
  for (const s of sounds) {
    if (s.start < base || s.start >= end) continue;
    const at = sec(s.start);
    const off = Math.min(length, at + (sec(s.start + s.ticks) - at) * 0.98);
    events.push({ at, on: true, ch: s.channel, midi: s.midi, vel: s.velocity }, { at: off, on: false, ch: s.channel, midi: s.midi, vel: 0 });
    tail = Math.max(tail, off);
  }
  // Pedal: keep the state from before the start position, follow the changes and let go at the end.
  const held = new Map<number, boolean>();
  const used = new Set<number>();
  for (const p of pedals) {
    if (p.at < base) held.set(p.channel, p.down);
    else if (p.at < end) control(sec(p.at), p.channel, { pedal: p.down ? 127 : 0 });
    else continue;
    used.add(p.channel);
  }
  for (const [ch, down] of held) if (down) control(0, ch, { pedal: 127 });
  for (const ch of used) control(length, ch, { pedal: 0 });
  events.sort((a, b) => a.at - b.at || Number(a.on) - Number(b.on));

  const clicks: Click[] = [];
  const timeline: Plan["timeline"] = [];
  for (let k = first; k <= last; k++) {
    const mi = order[k];
    for (const b of beats(score, mi)) clicks.push({ at: sec(offsets[k] + b.tick), accent: b.accent });
    for (const e of score.parts[0].measures[mi]?.events ?? []) timeline.push({ at: sec(offsets[k] + e.start), key: `${mi}:${e.start}` });
  }

  let lead = 0;
  if (countIn && last >= first) {
    // one measure at the tempo of the start, and whatever a pick-up bar leaves out of its own
    const m = order[first];
    const sig = timeAt(score, m);
    const full = (sig.num * PPQ * 4) / sig.den;
    const ticks = full + (m === 0 ? Math.max(0, full - measureLen(score, m)) : 0);
    const perTick = (time(base + 1) - time(base)) / rate;
    lead = ticks * perTick;
    const counted: Click[] = [];
    for (let pos = 0; pos < ticks; pos += beatTicks(sig)) counted.push({ at: (pos - ticks) * perTick, accent: pos % full === 0, count: true });
    // the count-in takes the place of the beats of a pick-up bar that it already marked
    clicks.unshift(...counted);
  }
  return { events, clicks, timeline, countIn: lead, length, tail };
}
