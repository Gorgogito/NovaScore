import { MIDIControllers } from "spessasynth_core";
import { WorkletSynthesizer } from "spessasynth_lib";
import processorUrl from "spessasynth_lib/dist/spessasynth_processor.min.js?url";
import type { Playback } from "./api";
import { mixer, plan, type PassageOptions, messages } from "./transport";
import type { Score } from "./types";

export const SOUNDFONT_URL = "/soundfonts/MuseScore_General.sf3";
const LOOKAHEAD = 0.35; // seconds of audio scheduled ahead

export interface PlayOptions extends PassageOptions {
  /** Start over at the end of the passage. */
  loop: boolean;
  /** Asked at every beat, so it can be switched while playing. */
  metronome: () => boolean;
}

/** Where the notes go instead of the built-in synthesizer. Times are milliseconds from `start`. */
export interface MidiOut {
  start: () => Promise<number>;
  send: (session: number, messages: [number, number[]][]) => Promise<void>;
  stop: (session: number) => Promise<void>;
}

/** SoundFont playback (MuseScore_General, MIT) through SpessaSynth (Apache-2.0). */
export class Player {
  private ctx: AudioContext | null = null;
  private synth: WorkletSynthesizer | null = null;
  private loading: Promise<void> | null = null;
  private raf = 0;
  private timer = 0;
  private channels = new Set<number>();
  private clicks = new Set<OscillatorNode>();
  /** A MIDI device to play on, and the playback in course on it. */
  out: MidiOut | null = null;
  private session: { out: MidiOut; id: number } | null = null;
  /** Counts the stops: a `play` still waiting for something must not go on after one. */
  private stops = 0;
  /** The user's own SoundFont, if any: its sounds take the place of the bundled ones it also has. */
  private custom: (() => Promise<ArrayBuffer>) | null = null;
  private customFailed: (error: unknown) => void = () => {};

  /** Load the synthesizer and SoundFont once. Safe to call repeatedly. */
  init(): Promise<void> {
    this.loading ??= (async () => {
      const ctx = new AudioContext();
      await ctx.audioWorklet.addModule(processorUrl);
      const synth = new WorkletSynthesizer(ctx);
      synth.connect(ctx.destination);
      const res = await fetch(SOUNDFONT_URL);
      if (!res.ok) throw new Error(`No se pudo cargar el SoundFont (${res.status})`);
      await synth.soundBankManager.addSoundBank(await res.arrayBuffer(), "main");
      await synth.isReady;
      // a SoundFont of the user's that cannot be loaded must not leave the app silent
      if (this.custom) await this.addCustom(synth, this.custom).catch(this.customFailed);
      this.ctx = ctx;
      this.synth = synth;
    })().catch((e) => {
      this.loading = null;
      throw e;
    });
    return this.loading;
  }

  /** Use a SoundFont of the user's (read by `source`), or only the bundled one (`null`). */
  async useSoundFont(source: (() => Promise<ArrayBuffer>) | null, failed: (error: unknown) => void) {
    const previous = this.custom;
    this.custom = source;
    this.customFailed = failed;
    if (!this.loading) return;
    await this.loading;
    const synth = this.synth!;
    this.synth?.stopAll(true);
    if (source) {
      await this.addCustom(synth, source).catch((e) => {
        this.custom = previous;
        failed(e);
      });
    } else if (previous && synth.soundBankManager.priorityOrder.includes("custom")) {
      await synth.soundBankManager.deleteSoundBank("custom");
    }
  }

  private async addCustom(synth: WorkletSynthesizer, source: () => Promise<ArrayBuffer>) {
    await synth.soundBankManager.addSoundBank(await source(), "custom");
    synth.soundBankManager.priorityOrder = ["custom", "main"];
  }

  /** The sounds come from the Rust core with ties already merged. */
  async play(score: Score, playback: Playback, options: PlayOptions, onTick: (key: string | null) => void, onEnd: () => void, onProblem: (error: unknown) => void) {
    this.stop();
    const asked = this.stops;
    await this.init();
    const ctx = this.ctx!;
    const synth = this.synth!;
    await ctx.resume();
    if (asked !== this.stops) return;

    // the MIDI device counts from here; the audio clock stays the one everything follows
    const out = this.out;
    let origin = 0;
    if (out) {
      const before = ctx.currentTime;
      const id = await out.start();
      origin = (before + ctx.currentTime) / 2;
      if (asked !== this.stops) return void out.stop(id);
      this.session = { out, id };
    }
    /** Messages waiting to be sent to the device. */
    let batch: [number, number[]][] = [];
    const when = (time: number) => (time - origin) * 1000;
    const flush = () => {
      if (!this.session || !batch.length) return;
      this.session.out.send(this.session.id, batch).catch(onProblem);
      batch = [];
    };

    score.parts.forEach((p, i) => {
      const ch = playback.channels[i];
      for (const [controller, value] of mixer(p)) {
        if (out) batch.push([when(ctx.currentTime), [0xb0 | ch, controller, value]]);
        else synth.controllerChange(ch, controller as 7, value);
      }
    });
    const { events, clicks, timeline, countIn, length, tail } = plan(score, playback, options);
    for (const e of events) this.channels.add(e.ch);
    const loop = options.loop && length > 0;

    const t0 = ctx.currentTime + 0.1 + countIn;
    /** Seconds before this pass through the passage. */
    let base = 0;
    let next = 0;
    let beat = 0;
    const pump = () => {
      const horizon = ctx.currentTime - t0 + LOOKAHEAD;
      for (;;) {
        while (beat < clicks.length && base + clicks[beat].at <= horizon) {
          const c = clicks[beat++];
          if (c.count || options.metronome()) this.click(t0 + base + c.at, c.accent);
        }
        while (next < events.length && base + events[next].at <= horizon) {
          const e = events[next++];
          const time = t0 + base + e.at;
          if (out) batch.push(...messages(e).map((m): [number, number[]] => [when(time), m]));
          else if (e.wheel !== undefined) synth.pitchWheel(e.ch, e.wheel, { time });
          else if (e.range !== undefined) for (const [, controller, value] of messages(e)) synth.controllerChange(e.ch, controller as 7, value, { time });
          else if (e.program !== undefined) synth.programChange(e.ch, e.program, { time });
          else if (e.pedal !== undefined) synth.controllerChange(e.ch, MIDIControllers.sustainPedal, e.pedal, { time });
          else if (e.on) synth.noteOn(e.ch, e.midi, e.vel, { time });
          else synth.noteOff(e.ch, e.midi, { time });
        }
        if (!loop || base + length > horizon) break;
        base += length;
        next = 0;
        // the count-in is only for the first pass
        beat = clicks.findIndex((c) => !c.count);
        if (beat < 0) beat = clicks.length;
      }
      flush();
    };
    pump();
    this.timer = window.setInterval(pump, 40);

    let last = -1;
    const follow = () => {
      const now = ctx.currentTime - t0;
      const t = loop && now > 0 ? now % length : now;
      let k = -1;
      for (let i = 0; i < timeline.length && timeline[i].at <= t; i++) k = i;
      if (k !== last) {
        last = k;
        onTick(k >= 0 ? timeline[k].key : null);
      }
      if (!loop && now > tail + 0.4) {
        this.stop();
        onEnd();
        return;
      }
      this.raf = requestAnimationFrame(follow);
    };
    this.raf = requestAnimationFrame(follow);
  }

  /** One beat of the metronome: a short tone of its own, whatever the mixer and the instruments do. */
  private click(time: number, accent: boolean) {
    const ctx = this.ctx!;
    const tone = ctx.createOscillator();
    const gain = ctx.createGain();
    tone.frequency.value = accent ? 1760 : 1175;
    gain.gain.setValueAtTime(accent ? 0.5 : 0.3, time);
    gain.gain.exponentialRampToValueAtTime(0.001, time + 0.05);
    tone.connect(gain).connect(ctx.destination);
    tone.start(time);
    tone.stop(time + 0.06);
    this.clicks.add(tone);
    tone.onended = () => {
      this.clicks.delete(tone);
      gain.disconnect();
    };
  }

  /** Sound one key of a MIDI keyboard (velocity 0 releases it). Silent until the SoundFont is loaded. */
  key(midi: number, velocity: number, program: number, percussion: boolean) {
    const synth = this.synth;
    if (!synth) return;
    const channel = percussion ? 9 : 15;
    if (!velocity) {
      synth.noteOff(channel, midi);
      return;
    }
    void this.ctx?.resume();
    if (!percussion) synth.programChange(channel, program);
    synth.noteOn(channel, midi, velocity);
  }

  stop() {
    cancelAnimationFrame(this.raf);
    clearInterval(this.timer);
    this.raf = 0;
    this.timer = 0;
    this.stops++;
    // releases what the device holds and forgets what was still to come
    void this.session?.out.stop(this.session.id);
    this.session = null;
    for (const ch of this.channels) {
      this.synth?.controllerChange(ch, MIDIControllers.sustainPedal, 0);
      this.synth?.pitchWheel(ch, 8192);
    }
    this.synth?.stopAll(true);
    // beats already scheduled must not be heard after stopping
    for (const tone of this.clicks) tone.disconnect();
    this.clicks.clear();
    this.channels.clear();
  }
}
