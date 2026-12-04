/** What the commands need from the MIDI input (kept apart so that they do not load Tauri's event API). */
export const MIDI_MAX = 8;

export interface MidiInput {
  devices: () => string[];
  current: () => string | null;
  select: (device: string | null) => unknown;
  refresh: (announce: boolean) => unknown;
}
