// npm test
import assert from "node:assert/strict";
import { test } from "node:test";
import { beats, messages, plan, wheelValue } from "../src/transport.ts";
import type { Score } from "../src/types.ts";

const bar = (ticks = 1920) => ({ events: [{ kind: "rest", start: 0, ticks }] });
const score = (bars: number, extra: object = {}) =>
  ({ time: { num: 4, den: 4 }, parts: [{ program: 0, volume: 100, measures: Array.from({ length: bars }, () => bar()) }], ...extra }) as unknown as Score;
// 120 quarters a minute: a quarter every half second
const playback = (order: number[], sounds: object[] = [], pedals: object[] = []) => ({ sounds, channels: [0], pedals, programs: [], order, tempos: [[0, 120]] }) as unknown as Parameters<typeof plan>[1];
const note = (start: number, ticks = 480) => ({ part: 0, channel: 0, start, ticks, midi: 60, velocity: 80 });
const at = (list: { at: number }[]) => list.map((x) => Math.round(x.at * 1000) / 1000);

test("beats follow the time signature, with compound time in dotted quarters", () => {
  assert.deepEqual(beats(score(1), 0).map((b) => b.tick), [0, 480, 960, 1440]);
  assert.deepEqual(beats(score(1), 0).map((b) => b.accent), [true, false, false, false]);
  const six = score(1, { time: { num: 6, den: 8 } });
  six.parts[0].measures[0] = bar(1440) as never;
  assert.deepEqual(beats(six, 0).map((b) => b.tick), [0, 720]);
});

test("the passage is the chosen measures, at the chosen speed", () => {
  const sounds = [note(0), note(1920), note(3840), note(5760)];
  const all = plan(score(4), playback([0, 1, 2, 3], sounds), { from: 0, speed: 100, countIn: false });
  assert.equal(all.length, 8);
  assert.equal(all.events.filter((e) => e.on).length, 4);
  assert.equal(all.clicks.length, 16);
  // measures 2 and 3 at half speed: twice as long, nothing from outside
  const some = plan(score(4), playback([0, 1, 2, 3], sounds), { from: 1, to: 2, speed: 50, countIn: false });
  assert.equal(some.length, 8);
  assert.deepEqual(at(some.events.filter((e) => e.on)), [0, 4]);
  assert.equal(some.clicks.length, 8);
  assert.equal(some.timeline.length, 2);
});

test("a passage follows the unfolded repeats to the first time its last measure comes", () => {
  const p = plan(score(2), playback([0, 1, 0, 1]), { from: 0, to: 1, speed: 100, countIn: false });
  assert.equal(p.length, 4);
});

test("notes and pedal do not hang over the end of the passage", () => {
  const p = plan(score(2), playback([0, 1], [note(1440, 1920)], [{ at: 0, channel: 0, down: true }]), { from: 0, to: 0, speed: 100, countIn: false });
  assert.equal(Math.max(...p.events.map((e) => e.at)), p.length);
  assert.deepEqual(p.events.filter((e) => e.pedal !== undefined).map((e) => e.pedal), [127, 0]);
});

test("the count-in is one measure before the passage, marked as such", () => {
  const p = plan(score(2), playback([0, 1]), { from: 0, speed: 100, countIn: true });
  assert.equal(p.countIn, 2);
  assert.deepEqual(at(p.clicks.filter((c) => c.count)), [-2, -1.5, -1, -0.5]);
  assert.equal(p.clicks.filter((c) => !c.count).length, 8);
});

test("a pick-up bar has the last beats, and the count-in leads up to them", () => {
  const s = score(2, { measure_lengths: [{ measure: 0, ticks: 480 }] });
  assert.deepEqual(beats(s, 0), [{ tick: 0, accent: false }]);
  const p = plan(s, playback([0, 1]), { from: 0, speed: 100, countIn: true });
  assert.equal(p.countIn, 3.5);
  assert.equal(p.clicks.filter((c) => c.count).length, 7);
});

test("bends set the range of the wheel, move it and leave it at rest", () => {
  const score = { parts: [{ program: 25, measures: [{ events: [] }] }], time: { num: 4, den: 4 } } as unknown as Parameters<typeof plan>[0];
  const p = { ...playback([0], [{ channel: 0, start: 0, ticks: 480, midi: 59, velocity: 80 }]), bends: [{ channel: 0, at: 0, cents: 200 }] };
  const { events } = plan(score, p, { from: 0, speed: 100, countIn: false });
  const sent = events.filter((e) => e.at === 0).flatMap(messages);
  // range 12 semitones, wheel at rest, then up a tone, all before the note
  assert.deepEqual(sent.slice(-7, -1), [[0xb0, 101, 0], [0xb0, 100, 0], [0xb0, 6, 12], [0xb0, 38, 0], [0xe0, 0, 64], [0xe0, wheelValue(200) & 127, wheelValue(200) >> 7]]);
  assert.deepEqual(sent.at(-1), [0x90, 59, 80]);
  assert.equal(wheelValue(200), 8192 + Math.trunc((200 * 8192) / 1200));
});
