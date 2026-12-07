/** Which files NovaScore opens, and how. The Rust side reads the score formats (`read_score`). */
export const SCORE_EXTENSIONS = ["nova", "mscz", "mscx", "musicxml", "xml", "mxl", "mid", "midi", "gp3", "gp4", "gp5"];
export const AUDIO_EXTENSIONS = ["wav", "mp3", "flac", "ogg", "oga", "m4a", "aac"];
export const PRINT_EXTENSIONS = ["pdf", "png", "jpg", "jpeg", "tif", "tiff", "bmp", "gif"];
export const RECENT_MAX = 10;

const extension = (path: string) => /\.([^.\\/]*)$/.exec(path)?.[1].toLowerCase() ?? "";

export type FileKind = "score" | "midi" | "audio" | "print";
/** Unknown extensions go to the score reader, which says it cannot open them. */
export function fileKind(path: string): FileKind {
  const ext = extension(path);
  if (AUDIO_EXTENSIONS.includes(ext)) return "audio";
  if (PRINT_EXTENSIONS.includes(ext)) return "print";
  return ext === "mid" || ext === "midi" ? "midi" : "score";
}

/** Filters of the «Abrir» dialog; the first one, which shows everything, is the one preselected. */
export const openFilters = () => [
  { name: "Todo lo que se puede abrir", extensions: [...SCORE_EXTENSIONS, ...AUDIO_EXTENSIONS, ...PRINT_EXTENSIONS] },
  { name: "NovaScore", extensions: ["nova"] },
  { name: "MuseScore", extensions: ["mscz", "mscx"] },
  { name: "MusicXML", extensions: ["musicxml", "xml", "mxl"] },
  { name: "MIDI", extensions: ["mid", "midi"] },
  { name: "Guitar Pro", extensions: ["gp3", "gp4", "gp5"] },
  { name: "Audio", extensions: AUDIO_EXTENSIONS },
  { name: "Partitura impresa (PDF o imagen)", extensions: PRINT_EXTENSIONS },
];

const parts = (path: string) => path.split(/[\\/]/);

/** File name for a menu; with the folder when two recent files share the name. */
export function recentLabel(list: string[], i: number): string {
  const path = list[i];
  if (!path) return "";
  const name = parts(path).pop()!;
  const repeated = list.filter((p) => parts(p).pop() === name).length > 1;
  return repeated ? `${name} (${parts(path).slice(-2, -1)[0] ?? ""})` : name;
}
