import type { Item } from "./adjust";
import type { starterOf } from "./instruments";
import type { Group, InstrumentChange, PartLayout } from "./types";
import type { AdjustPatch, Frame, HeaderFooter, StyleKind, TextStyle } from "./types";
import type { TempoMap } from "./tempo";
import { invoke } from "@tauri-apps/api/core";
import type { EventRef } from "./selection";

/** The score after a paste, with the first and last events written. */
export interface MidiStatus {
  devices: string[];
  current: string | null;
  error: string | null;
}

export type PitchEdit = { alter: number } | "enharmonic" | { move: number } | { set: Pitch };

export interface Pasted {
  score: Score;
  first: EventRef;
  last: EventRef;
}
import type { LayoutBreak, PageSetup, BeamMode, Numbering, StemDir, TextKind, EffectKind, GraceKind, HoldKind, ClefKind, BarlineKind, Jump, Marker, Pitch, Score, Spanner, SpannerKind, SpPos, Tech, GuitarKind, Transpose } from "./types";

export interface Entered {
  score: Score;
  measure: number;
  start: number;
}
export interface Sound {
  part: number;
  channel: number;
  start: number;
  ticks: number;
  midi: number;
  velocity: number;
}
export interface PartUpdate {
  name?: string;
  clef?: ClefKind;
  program?: number;
  volume?: number;
  pan?: number;
  reverb?: number;
  chorus?: number;
  muted?: boolean;
  solo?: boolean;
  percussion?: boolean;
  /** `null` clears the transposition. */
  transpose?: Transpose | null;
  /** Tablature: open strings; `null` hides the tab staff. */
  tuning?: number[] | null;
  capo?: number;
  /** Draw only the tablature. */
  tab_only?: boolean;
  /** Draw in white mensural notation. */
  mensural?: boolean;
  /** Own key signature (sharps positive); `null` makes the part follow the score's key again. */
  key?: number | null;
}
export interface PedalEvent {
  part: number;
  channel: number;
  at: number;
  down: boolean;
}
export interface Playback {
  sounds: Sound[];
  channels: number[];
  pedals: PedalEvent[];
  /** Pitch wheel movements of guitar bends and vibrato, in hundredths of a semitone. */
  bends?: { channel: number; at: number; cents: number }[];
  /** Changes of sound of the parts that change instrument. */
  programs?: { channel: number; at: number; program: number }[];
  /** Measures in playing order (repeats unfolded). */
  order: number[];
  /** Tempo along the playing time. */
  tempos: TempoMap;
}
type Imported = { score: Score; warnings: string[] };
/** Opciones de la transcripción de audio; sin un campo se usa el valor automático. */
export type AudioOptions = { minAmplitude?: number; minRelative?: number; tempo?: number; num?: number; den?: number; maxVoices?: number; engine?: "general" | "piano"; chords?: boolean };

export const api = {
  getScore: () => invoke<Score>("get_score"),
  newScore: (title: string, composer: string, num: number, den: number, fifths: number, measures: number, ensemble?: ReturnType<typeof starterOf>) =>
    invoke<Score>("new_score", { title, composer, num, den, fifths, measures, ...ensemble }),
  setView: (concertPitch: boolean, hideEmpty: boolean, hideInFirst: boolean) => invoke<Score>("set_view", { concertPitch, hideEmpty, hideInFirst }),
  setInstrumentChange: (part: number, measure: number, change: Omit<InstrumentChange, "measure"> | null) =>
    invoke<Score>("set_instrument_change", { part, measure, change: change && { measure, transpose: null, ...change } }),
  setGroup: (first: number, last: number, group: Group | null) => invoke<Score>("set_group", { first, last, group }),
  moveInstrument: (part: number, up: boolean) => invoke<Score>("move_instrument", { part, up }),
  open: (path: string) => invoke<Imported>("open_score", { path }),
  startupFile: () => invoke<string | null>("startup_file"),
  recentFiles: () => invoke<string[]>("recent_files"),
  addRecent: (path: string) => invoke<string[]>("add_recent", { path }),
  clearRecent: () => invoke<void>("clear_recent"),
  setHeader: (title: string, composer: string, subtitle: string, lyricist: string, copyright: string) => invoke<Score>("set_header", { title, composer, subtitle, lyricist, copyright }),
  setStyle: (textStyles: Partial<Record<StyleKind, TextStyle>>, headerFooter: HeaderFooter | null) => invoke<Score>("set_style", { textStyles, headerFooter }),
  setFrame: (measure: number, frame: Frame | null) => invoke<Score>("set_frame", { measure, frame }),
  loadStyle: (path: string) => invoke<Score>("load_style", { path }),
  saveStyle: (path: string) => invoke<void>("save_style", { path }),

  enterNote: (part: number, voice: number, measure: number, start: number, ticks: number, p: Pitch) =>
    invoke<Entered>("enter_note", { part, voice, measure, start, ticks, step: p.step, alter: p.alter, octave: p.octave }),
  enterChord: (part: number, voice: number, measure: number, start: number, ticks: number, pitches: Pitch[]) =>
    invoke<Entered>("enter_chord", { part, voice, measure, start, ticks, pitches }),
  midiRefresh: () => invoke<MidiStatus>("midi_refresh"),
  midiSelect: (device: string | null) => invoke<MidiStatus>("midi_select", { device }),
  midiOutRefresh: () => invoke<MidiStatus>("midi_out_refresh"),
  midiOutSelect: (device: string | null) => invoke<MidiStatus>("midi_out_select", { device }),
  /** A playback to the MIDI device begins now; its number goes with every message. */
  midiOutStart: () => invoke<number>("midi_out_start"),
  /** `[milliseconds from the start, bytes]`, sent ahead of time. */
  midiOutSend: (session: number, messages: [number, number[]][]) => invoke<void>("midi_out_send", { session, messages }),
  midiOutStop: (session: number) => invoke<void>("midi_out_stop", { session }),
  addPitch: (part: number, voice: number, measure: number, start: number, p: Pitch) =>
    invoke<Score>("add_pitch", { part, voice, measure, start, step: p.step, alter: p.alter, octave: p.octave }),
  toggleTie: (part: number, voice: number, measure: number, start: number) => invoke<Score>("toggle_tie", { part, voice, measure, start }),
  enterRest: (part: number, voice: number, measure: number, start: number, ticks: number) =>
    invoke<Entered>("enter_rest", { part, voice, measure, start, ticks }),
  makeTuplet: (part: number, voice: number, measure: number, start: number, actual: number, normal: number) =>
    invoke<Score>("make_tuplet", { part, voice, measure, start, actual, normal }),
  clearTuplet: (part: number, voice: number, measure: number, start: number) =>
    invoke<Score>("clear_tuplet", { part, voice, measure, start }),
  deleteEvent: (part: number, voice: number, measure: number, start: number) => invoke<Score>("delete_event", { part, voice, measure, start }),
  transpose: (part: number, voice: number, measure: number, start: number, semitones: number) =>
    invoke<Score>("transpose_event", { part, voice, measure, start, semitones }),

  setFigures: (part: number, voice: number, measure: number, start: number, text: string) =>
    invoke<Score>("set_figures", { part, voice, measure, start, text }),
  setFingering: (part: number, voice: number, measure: number, start: number, text: string) =>
    invoke<Score>("set_fingering", { part, voice, measure, start, text }),
  setText: (part: number, voice: number, measure: number, start: number, text: string) =>
    invoke<Score>("set_text", { part, voice, measure, start, text }),
  setTech: (part: number, voice: number, measure: number, start: number, tech: Tech | null) =>
    invoke<Score>("set_tech", { part, voice, measure, start, tech }),
  setString: (part: number, voice: number, measure: number, start: number, midi: number, string: number) =>
    invoke<Score>("set_string", { part, voice, measure, start, midi, string }),
  setLyricExtend: (part: number, voice: number, measure: number, start: number, verse: number, endMeasure: number | null, endTick: number) =>
    invoke<Score>("set_lyric_extend", { part, voice, measure, start, verse, endMeasure, endTick }),
  setLyric: (part: number, voice: number, measure: number, start: number, verse: number, text: string, syllabic: string) =>
    invoke<Score>("set_lyric", { part, voice, measure, start, verse, text, syllabic }),
  setDynamic: (part: number, voice: number, measure: number, start: number, dynamic: string | null) =>
    invoke<Score>("set_dynamic", { part, voice, measure, start, dynamic }),
  toggleArticulation: (part: number, voice: number, start: SpPos, end: SpPos, kind: string) =>
    invoke<Score>("toggle_articulation", { part, voice, startMeasure: start.measure, startTick: start.tick, endMeasure: end.measure, endTick: end.tick, kind }),
  toggleSpanner: (part: number, kind: SpannerKind, voice: number, start: SpPos, end: SpPos, endings?: number) =>
    invoke<Score>("toggle_spanner", { part, kind, voice, startMeasure: start.measure, startTick: start.tick, endMeasure: end.measure, endTick: end.tick, endings: endings ?? null }),
  toggleRepeat: (measure: number, start: boolean) => invoke<Score>("toggle_repeat", { measure, start }),
  toggleMarker: (measure: number, marker: Marker) => invoke<Score>("toggle_marker", { measure, marker }),
  setJump: (measure: number, jump: Jump | null) => invoke<Score>("set_jump", { measure, jump }),
  removeSpanners: (part: number, voice: number, start: SpPos, end: SpPos) =>
    invoke<Score>("remove_spanners", { part, voice, startMeasure: start.measure, startTick: start.tick, endMeasure: end.measure, endTick: end.tick }),

  /** Edits over a selection: one undo step each. */
  deleteEvents: (events: EventRef[]) => invoke<Score>("delete_events", { events }),
  transposeEvents: (events: EventRef[], semitones: number) => invoke<Score>("transpose_events", { events, semitones }),
  toggleArticulationEvents: (events: EventRef[], kind: string) => invoke<Score>("toggle_articulation_events", { events, kind }),
  addGrace: (part: number, voice: number, measure: number, start: number, kind: GraceKind) => invoke<Score>("add_grace", { part, voice, measure, start, kind }),
  editGrace: (part: number, voice: number, measure: number, start: number, index: number, edit: PitchEdit) => invoke<Score>("edit_grace", { part, voice, measure, start, index, edit }),
  removeGrace: (part: number, voice: number, measure: number, start: number, index: number) => invoke<Score>("remove_grace", { part, voice, measure, start, index }),
  toggleGraceSlur: (part: number, voice: number, measure: number, start: number) => invoke<Score>("toggle_grace_slur", { part, voice, measure, start }),
  setTextOf: (part: number, voice: number, measure: number, start: number, kind: TextKind, text: string) => invoke<Score>("set_text_of", { part, voice, measure, start, kind, text }),
  setRehearsal: (measure: number, text: string) => invoke<Score>("set_rehearsal", { measure, text }),
  /** `view` is the first staff of the part being looked at, or `null` for the full score. */
  setAdjust: (items: Item[], patch: AdjustPatch, view: number | null) => invoke<Score>("set_adjust", { items, patch, view }),
  setPartLayout: (part: number, layout: PartLayout) => invoke<Score>("set_part_layout", { part, layout }),
  setPage: (page: PageSetup | null) => invoke<Score>("set_page", { page }),
  toggleBreak: (measure: number, kind: LayoutBreak, view: number | null) => invoke<Score>("toggle_break", { measure, kind, view }),
  setNumbering: (kind: Numbering) => invoke<Score>("set_numbering", { kind }),
  moveToStaff: (refs: EventRef[], up: boolean) => invoke<Score>("move_to_staff", { refs, up }),
  setStem: (events: EventRef[], dir: StemDir | null) => invoke<Score>("set_stem", { events, dir }),
  setBeam: (events: EventRef[], mode: BeamMode | null) => invoke<Score>("set_beam", { events, mode }),
  toggleEffect: (events: EventRef[], kind: EffectKind) => invoke<Score>("toggle_effect", { events, kind }),
  toggleGuitar: (events: EventRef[], kind: GuitarKind) => invoke<Score>("toggle_guitar", { events, kind }),
  toggleHold: (events: EventRef[], kind: HoldKind) => invoke<Score>("toggle_hold", { events, kind }),
  setDynamicEvents: (events: EventRef[], dynamic: string) => invoke<Score>("set_dynamic_events", { events, dynamic }),
  toggleSpanners: (spanners: { part: number; spanner: Spanner }[]) => invoke<Score>("toggle_spanners", { spanners }),
  removeSpannersSpans: (spans: { part: number; voice: number; from: SpPos; to: SpPos }[]) => invoke<Score>("remove_spanners_spans", { spans }),

  setClefAt: (part: number, measure: number, tick: number, clef: ClefKind) => invoke<Score>("set_clef_at", { part, measure, tick, clef }),
  removeClef: (part: number, measure: number, tick: number) => invoke<Score>("remove_clef", { part, measure, tick }),
  setJoined: (part: number, joined: boolean) => invoke<Score>("set_joined", { part, joined }),
  /** `staves`: the clef of every staff of the instrument. */
  /** Tuning (`null`: no tablature) and capo. With `keepFrets` the notes move with the strings. */
  setGuitar: (part: number, tuning: number[] | null, capo: number, keepFrets: boolean) => invoke<Score>("set_guitar", { part, tuning, capo, keepFrets }),
  addPart: (name: string, staves: ClefKind[], program: number, percussion: boolean, transpose?: Transpose, tuning?: number[]) =>
    invoke<Score>("add_part", { name, staves, program, percussion, transpose: transpose ?? null, tuning: tuning ?? null }),
  removePart: (part: number) => invoke<Score>("remove_part", { part }),
  updatePart: (part: number, update: PartUpdate) => invoke<Score>("update_part", { part, update }),

  addMeasures: (count: number) => invoke<Score>("add_measures", { count }),
  copyEvents: (refs: EventRef[]) => invoke<void>("copy_events", { refs }),
  cutEvents: (refs: EventRef[]) => invoke<Score>("cut_events", { refs }),
  pasteEvents: (part: number, voice: number, measure: number, start: number) => invoke<Pasted>("paste_events", { part, voice, measure, start }),
  repeatEvents: (refs: EventRef[]) => invoke<Pasted>("repeat_events", { refs }),
  setDuration: (part: number, voice: number, measure: number, start: number, ticks: number) => invoke<Score>("set_duration", { part, voice, measure, start, ticks }),
  editPitch: (part: number, voice: number, measure: number, start: number, which: number | null, edit: PitchEdit) => invoke<Score>("edit_pitch", { part, voice, measure, start, which, edit }),
  removePitch: (part: number, voice: number, measure: number, start: number, midi: number) => invoke<Score>("remove_pitch", { part, voice, measure, start, midi }),
  insertMeasures: (at: number, count: number) => invoke<Score>("insert_measures", { at, count }),
  deleteMeasures: (from: number, to: number) => invoke<Score>("delete_measures", { from, to }),
  setTime: (measure: number, num: number, den: number) => invoke<Score>("set_time", { measure, num, den }),
  setMeasureLen: (measure: number, ticks: number | null) => invoke<Score>("set_measure_len", { measure, ticks }),
  setBarline: (measure: number, kind: BarlineKind | null) => invoke<Score>("set_barline", { measure, kind }),
  setFifths: (fifths: number) => invoke<Score>("set_fifths", { fifths }),
  /** Tonalidad desde el compás `measure` (0-based) hasta el siguiente cambio; en el 0 es la inicial. */
  /** Transpone de `from` a `to` (compases 0-based, incluidos) con armadura y cifrado. */
  transposeRange: (from: number, to: number, semitones: number) => invoke<Score>("transpose_range", { from, to, semitones }),
  setKey: (measure: number, fifths: number) => invoke<Score>("set_key", { measure, fifths }),
  setTempoAt: (measure: number, tick: number, bpm: number) => invoke<Score>("set_tempo_at", { measure, tick, bpm }),
  removeTempo: (measure: number, tick: number) => invoke<Score>("remove_tempo", { measure, tick }),
  detectChords: () => invoke<Score>("detect_chords"),
  setChord: (measure: number, tick: number, text: string, view: number | null) => invoke<Score>("set_chord", { measure, tick, text, view }),
  setFretDiagram: (measure: number, tick: number, text: string) => invoke<Score>("set_fret_diagram", { measure, tick, text }),
  clearChords: () => invoke<Score>("clear_chords"),
  undo: () => invoke<Score>("undo"),
  redo: () => invoke<Score>("redo"),

  getSounds: () => invoke<Playback>("get_sounds"),
  setSwing: (measure: number, unit: number, ratio: number) => invoke<Score>("set_swing", { measure, unit, ratio }),
  readSoundfont: (path: string) => invoke<ArrayBuffer>("read_soundfont", { path }),
  save: (path: string) => invoke<void>("save_score", { path }),
  /** Copia de seguridad del trabajo sin guardar (en los datos de la app). */
  autosave: () => invoke<void>("autosave"),
  recoveryInfo: () => invoke<{ title: string; age_secs: number } | null>("recovery_info"),
  recoverScore: () => invoke<Score>("recover_score"),
  discardRecovery: () => invoke<void>("discard_recovery"),
  exportPdf: (path: string, svgs: string[]) => invoke<void>("export_pdf", { path, svgs }),
  /** One PNG or SVG per page. Gives back the files in the way, writing nothing, unless `overwrite`. */
  exportImages: (path: string, svgs: string[], dpi: number, overwrite: boolean) => invoke<string[]>("export_images", { path, svgs, dpi, overwrite }),
  writeVideo: (path: string, bytes: ArrayBuffer) => invoke<void>("write_video", new Uint8Array(bytes), { headers: { path: encodeURIComponent(path) } }),
  writeWav: (path: string, bytes: ArrayBuffer) => invoke<void>("write_wav", new Uint8Array(bytes), { headers: { path: encodeURIComponent(path) } }),
  startupExportPart: () => invoke<number | null>("startup_export_part"),
  startupExport: () => invoke<string | null>("startup_export"),
  quit: () => invoke<void>("quit"),
  exportMscz: (path: string) => invoke<void>("export_mscz", { path }),
  exportMidi: (path: string) => invoke<void>("export_midi", { path }),
  exportMusicxml: (path: string) => invoke<void>("export_musicxml", { path }),
  importMusicxml: (path: string) => invoke<Imported>("import_musicxml", { path }),
  importMscz: (path: string) => invoke<Imported>("import_mscz", { path }),
  importMidi: (path: string) => invoke<Imported>("import_midi", { path }),
  pianoModelStatus: () => invoke<string | null>("piano_model_status"),
  downloadPianoModel: () => invoke<string>("download_piano_model"),
  cancelPianoDownload: () => invoke<void>("cancel_piano_download"),
  deletePianoModel: () => invoke<void>("delete_piano_model"),
  addAccompaniment: (style: "bass" | "blocks" | "arpeggio") => invoke<{ score: Score; part: number }>("add_accompaniment", { style }),
  /** `phrase` > 0: secuencia de los últimos compases `steps` grados más arriba/abajo; 0: compás final con la tónica. `part` del resultado = primer compás nuevo. */
  continuePhrase: (part: number, phrase: number, steps: number, kind: "degrees" | "semitones" | "invert" = "degrees") => invoke<{ score: Score; part: number }>("continue_phrase", { part, phrase, steps, kind }),
  /** Cifrado de acordes: de la melodía de `part` o, con `progression` (números romanos), esa progresión. `part` del resultado = acordes escritos. */
  harmonize: (part: number, minor: boolean, progression?: string, perBar = 1, opts: { sevenths?: boolean; inversions?: boolean; secondary?: boolean; variant?: number } = {}) => invoke<{ score: Score; part: number }>("harmonize", { part, minor, progression: progression ?? null, perBar, sevenths: !!opts.sevenths, inversions: !!opts.inversions, secondary: !!opts.secondary, variant: opts.variant ?? 0 }),
  reviewScore: () => invoke<{ part: number; voice: number; measure: number; tick: number; kind: string; message: string }[]>("review_score"),
  omrStartup: () => invoke<{ state: "none" | "running" | "done"; name?: string; imported?: Imported; error?: string }>("omr_startup"),
  omrStatus: () => invoke<{ found: boolean; path?: string; source?: string }>("omr_status"),
  setOmrPath: (path: string | null) => invoke<{ found: boolean; path?: string; source?: string }>("set_omr_path", { path }),
  importOmr: (path: string) => invoke<Imported>("import_omr", { path }),
  cancelOmr: () => invoke<void>("cancel_omr"),
  importAudio: (path: string, options: AudioOptions) => invoke<Imported>("import_audio", { path, options }),
};
