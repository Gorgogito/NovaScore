/** The score as audio, rendered off line with the same synthesizer as playback. No browser here, so
 *  `tests/audioExport.test.ts` can listen to it with plain Node. */
import { audioToWav, SoundBankLoader, SpessaSynthProcessor } from "spessasynth_core";
import type { Playback } from "./api";
import { mixer, plan, messages } from "./transport.ts";
import type { Score } from "./types.ts";

export const SAMPLE_RATE = 44100;
const BLOCK = 128;
/** Seconds rendered after the last note, for its release and the reverb; the silence at the end is cut. */
const RELEASE = 4;
const LIMIT = 3600;
const SILENCE = 1e-4;

/** `banks` in order of priority: the user's SoundFont, if any, before the bundled one. Each is emptied by loading.
 *  `progress` (0 to 1) is called now and then, and waited for, so that the interface stays alive. */
export async function renderAudio(banks: ArrayBuffer[], score: Score, playback: Playback, progress: (done: number) => unknown = () => {}): Promise<[Float32Array, Float32Array]> {
  const { events, length, tail } = plan(score, playback, { from: 0, speed: 100, countIn: false });
  const seconds = Math.max(length, tail + RELEASE);
  if (seconds > LIMIT) throw new Error("La pieza dura más de una hora");

  const synth = new SpessaSynthProcessor(SAMPLE_RATE, { eventsEnabled: false });
  banks.forEach((bytes, i) => synth.soundBankManager.addSoundBank(SoundBankLoader.fromArrayBuffer(bytes), `bank${i}`));
  synth.soundBankManager.priorityOrder = banks.map((_, i) => `bank${i}`);
  await synth.ready;
  const channel = (n: number) => {
    while (synth.midiChannels.length <= n) synth.createMIDIChannel();
  };
  score.parts.forEach((p, i) => {
    channel(playback.channels[i]);
    for (const [controller, value] of mixer(p)) synth.controllerChange(playback.channels[i], controller as 7, value);
  });

  const total = Math.ceil(seconds * SAMPLE_RATE);
  const left = new Float32Array(total);
  const right = new Float32Array(total);
  const sample = (at: number) => Math.round(at * SAMPLE_RATE);
  let next = 0;
  let pos = 0;
  let told = Date.now();
  while (pos < total) {
    for (; next < events.length && sample(events[next].at) <= pos; next++) {
      const e = events[next];
      channel(e.ch);
      if (e.wheel !== undefined) synth.pitchWheel(e.ch, e.wheel);
      else if (e.range !== undefined) for (const [, controller, value] of messages(e)) synth.controllerChange(e.ch, controller as 7, value);
      else if (e.program !== undefined) synth.programChange(e.ch, e.program);
      else if (e.pedal !== undefined) synth.controllerChange(e.ch, 64, e.pedal);
      else if (e.on) synth.noteOn(e.ch, e.midi, e.vel);
      else synth.noteOff(e.ch, e.midi);
    }
    const until = next < events.length ? Math.min(total, sample(events[next].at)) : total;
    const n = Math.min(BLOCK, until - pos);
    synth.process(left, right, pos, n);
    pos += n;
    if (Date.now() - told > 200) {
      await progress(pos / total);
      told = Date.now();
    }
  }

  // the written length stays; what is only silence after it goes
  let end = total;
  while (end > 0 && Math.abs(left[end - 1]) < SILENCE && Math.abs(right[end - 1]) < SILENCE) end--;
  end = Math.min(total, Math.max(sample(length), end + sample(0.2)));
  return [left.slice(0, end), right.slice(0, end)];
}

/** A 16-bit stereo WAVE file, as loud as it can be without clipping. */
export function wavFile(audio: [Float32Array, Float32Array], title: string): ArrayBuffer {
  const heard = audio.some((side) => side.some((v) => Math.abs(v) >= SILENCE));
  return audioToWav(audio, SAMPLE_RATE, { normalizeAudio: heard, metadata: { title } });
}
