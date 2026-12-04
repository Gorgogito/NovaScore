import { createSignal, onCleanup } from "solid-js";
import { api } from "../api";
import { Player } from "../playback";
import type { Editor } from "./editor";

export function createPlayback(ed: Editor) {
  const [playing, setPlaying] = createSignal<string | null>(null);
  const [isPlaying, setIsPlaying] = createSignal(false);
  const player = new Player();
  onCleanup(() => player.stop());

  /** Warm up the synthesizer and SoundFont in the background. */
  const init = () => {
    player.init().then(() => ed.setStatus((s) => (s.startsWith("Pulsa N") ? "Sonidos cargados. " + s : s))).catch((e) => ed.setStatus(`Sonido no disponible: ${e}`));
  };

  const stop = () => {
    setIsPlaying(false);
    setPlaying(null);
  };

  const toggle = async () => {
    if (isPlaying()) {
      player.stop();
      stop();
      return;
    }
    setIsPlaying(true);
    try {
      const sounds = await api.getSounds();
      await player.play(ed.score()!, sounds, ed.cursor().m, setPlaying, stop);
    } catch (e) {
      setIsPlaying(false);
      ed.setStatus(`No se pudo reproducir: ${e}`);
    }
  };

    const key = (midi: number, velocity: number, program: number, percussion: boolean) => player.key(midi, velocity, program, percussion);

  return { playing, isPlaying, init, toggle, key };
}

export type Playback = ReturnType<typeof createPlayback>;
