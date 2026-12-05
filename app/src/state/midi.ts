/** The MIDI keyboard: which device is open, hearing its keys and writing what is played. */
import { programAt, transposeAt } from "../types";
import { listen } from "@tauri-apps/api/event";
import { createSignal, onCleanup } from "solid-js";
import { api, type MidiStatus } from "../api";
import type { Editor } from "./editor";
import type { MidiInput } from "./midiTypes";
import type { Playback } from "./playback";

export function createMidi(ed: Editor, playback: Playback, busy: () => boolean) {
  const [devices, setDevices] = createSignal<string[]>([]);
  const [current, setCurrent] = createSignal<string | null>(null);

  const show = (s: MidiStatus) => {
    setDevices(s.devices);
    setCurrent(s.current);
  };
  const apply = async (request: Promise<MidiStatus>, announce: boolean) => {
    try {
      const s = await request;
      show(s);
      if (s.error) ed.setStatus(s.error);
      else if (announce) ed.setStatus(s.current ? `Entrada MIDI: ${s.current}.` : s.devices.length ? "Entrada MIDI desactivada." : "No hay dispositivos MIDI conectados.");
    } catch (e) {
      ed.setStatus(`Entrada MIDI no disponible: ${e}`);
    }
  };

  // chords arrive faster than they are written: one at a time, in order
  let queue: Promise<unknown> = Promise.resolve();
  const unlisten = [
    listen<number[]>("midi-chord", (e) => {
      queue = queue.then(() => (busy() ? undefined : ed.enterMidi(e.payload))).catch((err) => ed.setStatus(String(err)));
    }),
    listen<{ note: number; velocity: number }>("midi-key", (e) => {
      const s = ed.score();
      const part = s?.parts[ed.cursor().part];
      if (!part) return;
      // what is played is the written note: a transposing instrument sounds elsewhere
      const shift = part.percussion ? 0 : (transposeAt(s!, part, ed.cursor().m)?.chromatic ?? 0);
      playback.key(Math.max(0, Math.min(127, e.payload.note + shift)), e.payload.velocity, programAt(part, ed.cursor().m), !!part.percussion);
    }),
  ];
  onCleanup(() => unlisten.forEach((u) => void u.then((f) => f())));

  const input: MidiInput & { start: () => Promise<void> } = {
    devices,
    current,
    select: (device) => apply(api.midiSelect(device), true),
    refresh: (announce) => apply(api.midiRefresh(), announce),
    // silent unless something fails: the status bar has other things to say on start
    start: () => apply(api.midiRefresh(), false),
  };
  return input;
}
