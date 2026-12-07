import { createSignal, onCleanup } from "solid-js";
import { save } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { Player, SOUNDFONT_URL, type MidiOut } from "../playback";
import type { Editor } from "./editor";

export const SPEEDS = [25, 50, 60, 70, 80, 90, 100, 110, 125, 150, 200];

const stored = (key: string) => localStorage.getItem(`novascore.${key}`);
const store = (key: string, value: string) => localStorage.setItem(`novascore.${key}`, value);

export function createPlayback(ed: Editor) {
  const [playing, setPlaying] = createSignal<string | null>(null);
  const [isPlaying, setIsPlaying] = createSignal(false);
  const [metronome, setMetronome] = createSignal(stored("metronome") === "1");
  const [countIn, setCountIn] = createSignal(stored("countIn") === "1");
  const [speed, setSpeedSignal] = createSignal(SPEEDS.find((x) => x === Number(stored("speed"))) ?? 100);
  const [loop, setLoop] = createSignal(false);
  const player = new Player();
  onCleanup(() => player.stop());

  /** The user's SoundFont (a path), remembered between sessions. */
  const [soundfont, setSoundfontSignal] = createSignal(stored("soundfont") || null);
  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
  const loadSoundfont = async (path: string | null) => {
    let failure: unknown;
    await player.useSoundFont(path ? () => api.readSoundfont(path) : null, (e) => {
      failure = e;
      ed.setStatus(`No se pudo usar el SoundFont «${fileName(path ?? "")}»: ${e}. Suena el incluido.`);
    });
    return failure === undefined;
  };
  void loadSoundfont(soundfont());
  const setSoundfont = async (path: string | null) => {
    if (isPlaying()) await toggle();
    // before anything has sounded the synthesizer is not there yet: load it to know whether the file is good
    if (path) await player.init();
    if (!(await loadSoundfont(path))) return;
    setSoundfontSignal(path);
    store("soundfont", path ?? "");
    ed.setStatus(path ? `SoundFont: ${fileName(path)}. Lo que no tenga suena con el incluido.` : "Suena el SoundFont incluido.");
  };

  /** Warm up the synthesizer and SoundFont in the background. */
  const init = () => {
    player.init().then(() => ed.setStatus((s) => (s.startsWith("Pulsa N") ? "Sonidos cargados. " + s : s))).catch((e) => ed.setStatus(`Sonido no disponible: ${e}`));
  };

  const stop = () => {
    setIsPlaying(false);
    setPlaying(null);
  };

  /** What is played now: from the cursor to the end, or the selected measures when looping. */
  let passage: { from: number; to?: number } = { from: 0 };
  const start = async (count: boolean) => {
    setIsPlaying(true);
    try {
      const sounds = await api.getSounds();
      await player.play(ed.score()!, sounds, { ...passage, speed: speed(), countIn: count, loop: loop(), metronome }, setPlaying, stop, (e) => ed.setStatus(String(e)));
    } catch (e) {
      setIsPlaying(false);
      ed.setStatus(`No se pudo reproducir: ${e}`);
    }
  };
  const choosePassage = (from: number) => {
    const measures = loop() ? (ed.selection()?.refs.map((r) => r.measure) ?? []) : [];
    passage = measures.length ? { from: Math.min(...measures), to: Math.max(...measures) } : { from };
  };

  const toggle = async () => {
    if (isPlaying()) {
      player.stop();
      stop();
      return;
    }
    choosePassage(ed.cursor().m);
    await start(countIn());
  };

  /** Carry on with the new settings from the measure being heard. */
  const restart = async () => {
    if (!isPlaying()) return;
    const heard = playing() === null ? passage.from : Number(playing()!.split(":")[0]);
    player.stop();
    choosePassage(heard);
    await start(false);
  };

  const toggleMetronome = () => {
    setMetronome(!metronome());
    store("metronome", metronome() ? "1" : "0");
  };
  const toggleCountIn = () => {
    setCountIn(!countIn());
    store("countIn", countIn() ? "1" : "0");
  };
  const toggleLoop = async () => {
    setLoop(!loop());
    ed.setStatus(loop() ? "Bucle: se repiten los compases seleccionados o, sin selección, desde el cursor hasta el final." : "Bucle desactivado.");
    await restart();
  };
  const setSpeed = async (value: number) => {
    setSpeedSignal(value);
    store("speed", String(value));
    await restart();
  };

  let rendering = false;
  /** The whole piece to a WAVE file, as it plays: repeats, mixer and the SoundFont in use. */
  const writeAudio = async (path: string) => {
    if (rendering) return;
    rendering = true;
    try {
      ed.setStatus("Generando el audio…");
      const score = ed.score()!;
      const sounds = await api.getSounds();
      const res = await fetch(SOUNDFONT_URL);
      if (!res.ok) throw new Error(`No se pudo cargar el SoundFont (${res.status})`);
      const banks = [await res.arrayBuffer()];
      let note = "";
      const own = soundfont();
      if (own) await api.readSoundfont(own).then((b) => banks.unshift(b)).catch((e) => (note = ` Con el SoundFont incluido: ${e}`));
      // loaded when first needed: it brings the whole synthesizer into the page
      const { renderAudio, wavFile } = await import("../audioExport");
      const audio = await renderAudio(banks, score, sounds, async (done) => {
        ed.setStatus(`Generando el audio… ${Math.round(done * 100)} %`);
        await new Promise((r) => setTimeout(r));
      });
      await api.writeWav(path, wavFile(audio, score.title));
      ed.setStatus(`Exportado: ${path}${note}`);
    } catch (e) {
      ed.setStatus(`No se pudo exportar el audio: ${e}`);
    } finally {
      rendering = false;
    }
  };
  const exportAudio = async () => {
    const path = await save({ filters: [{ name: "Audio WAV", extensions: ["wav"] }], defaultPath: `${ed.score()!.title.replace(/[\/:*?"<>|]/g, "_").trim() || "Sin título"}.wav` });
    if (path) await writeAudio(path);
  };

  /** The piece as a video: the pages follow the music, as it plays (so it takes as long as the piece). */
  const exportVideo = async () => {
    if (rendering) return;
    const { pickFormat, recordVideo } = await import("../videoExport");
    const format = pickFormat();
    if (!format) return ed.setStatus("Este sistema no sabe grabar vídeo.");
    const name = ed.score()!.title.replace(/[\/:*?"<>|]/g, "_").trim() || "Sin título";
    const path = await save({ filters: [{ name: format.ext === "mp4" ? "Vídeo MP4" : "Vídeo WebM", extensions: [format.ext] }], defaultPath: `${name}.${format.ext}` });
    if (!path) return;
    rendering = true;
    let cancel = false;
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") cancel = true; };
    window.addEventListener("keydown", onKey);
    try {
      const score = ed.score()!;
      const sounds = await api.getSounds();
      const res = await fetch(SOUNDFONT_URL);
      if (!res.ok) throw new Error(`No se pudo cargar el SoundFont (${res.status})`);
      const banks = [await res.arrayBuffer()];
      const own = soundfont();
      if (own) await api.readSoundfont(own).then((b) => banks.unshift(b)).catch(() => {});
      const bytes = await recordVideo(score, { banks, playback: sounds, format, progress: (t) => ed.setStatus(t), cancelled: () => cancel });
      if (!bytes) return ed.setStatus("Se canceló la grabación del vídeo.");
      await api.writeVideo(path, bytes);
      ed.setStatus(`Exportado: ${path}`);
    } catch (e) {
      ed.setStatus(`No se pudo exportar el vídeo: ${e}`);
    } finally {
      window.removeEventListener("keydown", onKey);
      rendering = false;
    }
  };

  /** Play on a MIDI device, or (`null`) on the built-in synthesizer. */
  const setOutput = (out: MidiOut | null) => {
    if (player.out === out) return;
    if (isPlaying()) {
      player.stop();
      stop();
    }
    player.out = out;
  };

  const key = (midi: number, velocity: number, program: number, percussion: boolean) => player.key(midi, velocity, program, percussion);

  return { playing, isPlaying, init, toggle, key, metronome, toggleMetronome, countIn, toggleCountIn, loop, toggleLoop, speed, setSpeed, soundfont, setSoundfont, exportAudio, exportVideo, setOutput };
}

export type Playback = ReturnType<typeof createPlayback>;
