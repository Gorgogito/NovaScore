// npm test — the exported audio, listened to with the bundled SoundFont.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { renderAudio, SAMPLE_RATE, wavFile } from "../src/audioExport.ts";
import type { Score } from "../src/types.ts";

const font = readFileSync(new URL("../public/soundfonts/MuseScore_General.sf3", import.meta.url));
const bank = () => font.buffer.slice(font.byteOffset, font.byteOffset + font.byteLength) as ArrayBuffer;

// one 4/4 measure at 120: two seconds. A flute holds A4 (440 Hz) for the first second.
const score = (mix: object = {}) => ({ time: { num: 4, den: 4 }, parts: [{ program: 73, volume: 100, measures: [{ events: [] }], ...mix }] }) as unknown as Score;
const playback = (sounds: object[]) => ({ sounds, channels: [0], pedals: [], programs: [], order: [0], tempos: [[0, 120]] }) as unknown as Parameters<typeof renderAudio>[2];
const a4 = { part: 0, channel: 0, start: 0, ticks: 960, midi: 69, velocity: 90 };

const power = (x: Float32Array, from: number, to: number) => {
  let sum = 0;
  for (let i = Math.round(from * SAMPLE_RATE); i < Math.round(to * SAMPLE_RATE); i++) sum += (x[i] ?? 0) ** 2;
  return Math.sqrt(sum / ((to - from) * SAMPLE_RATE));
};
/** Strength of one frequency (Goertzel). */
const at = (x: Float32Array, hz: number, from: number, to: number) => {
  const k = 2 * Math.cos((2 * Math.PI * hz) / SAMPLE_RATE);
  let a = 0;
  let b = 0;
  for (let i = Math.round(from * SAMPLE_RATE); i < Math.round(to * SAMPLE_RATE); i++) [a, b] = [x[i] + k * a - b, a];
  return Math.sqrt(Math.max(0, a * a + b * b - k * a * b));
};

test("the audio has the note, at its time and pitch, and lasts what the piece lasts", async () => {
  const [left, right] = await renderAudio([bank()], score(), playback([a4]));
  assert.ok(left.length >= 2 * SAMPLE_RATE && left.length < 6 * SAMPLE_RATE, `${left.length / SAMPLE_RATE} s`);
  assert.ok(power(left, 0.2, 0.9) > 0.01, "the note sounds");
  assert.ok(power(left, 1.8, 2) < power(left, 0.2, 0.9) / 20, "and stops");
  assert.ok(at(left, 440, 0.2, 0.9) > 10 * Math.max(at(left, 415.3, 0.2, 0.9), at(left, 466.16, 0.2, 0.9)), "it is an A");
  assert.ok(right.length === left.length);
});

test("pan and reverb of the mixer are in the file", async () => {
  const [left, right] = await renderAudio([bank()], score({ pan: 0 }), playback([a4]));
  assert.ok(power(left, 0.2, 0.9) > 10 * power(right, 0.2, 0.9), "all on the left");
  const [dry] = await renderAudio([bank()], score(), playback([a4]));
  const [wet] = await renderAudio([bank()], score({ reverb: 127 }), playback([a4]));
  assert.ok(power(wet, 1.3, 1.6) > 2 * power(dry, 1.3, 1.6), `${power(wet, 1.3, 1.6)} ${power(dry, 1.3, 1.6)}`);
});

test("the WAVE file is 16-bit stereo, as loud as it can be", async () => {
  const progress: number[] = [];
  const audio = await renderAudio([bank()], score(), playback([a4]), (done) => progress.push(done));
  const view = new DataView(wavFile(audio, "Prueba"));
  const text = (at: number) => String.fromCharCode(...[0, 1, 2, 3].map((i) => view.getUint8(at + i)));
  assert.deepEqual([text(0), text(8)], ["RIFF", "WAVE"]);
  assert.deepEqual([view.getUint16(22, true), view.getUint32(24, true), view.getUint16(34, true)], [2, SAMPLE_RATE, 16]);
  let peak = 0;
  for (let i = 44; i + 1 < view.byteLength; i += 2) peak = Math.max(peak, Math.abs(view.getInt16(i, true)));
  assert.ok(peak > 30000, `${peak}`);
  assert.ok(progress.every((p) => p > 0 && p <= 1));
  // nothing to hear is not an error
  assert.ok(wavFile(await renderAudio([bank()], score(), playback([])), "t").byteLength > 44);
});
