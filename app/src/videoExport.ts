/** The score as a video: the page that scrolls to the system being played, a cursor over the note that sounds, and
 *  the audio of the piece (the same synthesizer as playback). It is recorded as it plays, so it lasts as long as the
 *  piece; the browser's own `MediaRecorder` encodes it (MP4 where the system can, WebM otherwise). */
import type { Playback } from "./api";
import { STAFF_H, type LayoutResult } from "./layout";
import { scorePages } from "./pdfExport";
import { plan } from "./transport";
import type { Score } from "./types";
import { renderAudio, SAMPLE_RATE } from "./audioExport";

export const VIDEO_W = 1280;
export const VIDEO_H = 720;
const FPS = 30;
/** Seconds of the first position shown before the music starts. */
const LEAD = 0.6;

export interface Spot {
  page: number;
  /** Notehead x, and the top and bottom of the system it is in (page units). */
  x: number;
  top: number;
  bottom: number;
}

/** Where each event of the first staff is on the pages, by `measure:start` (what `plan` names them). */
export function spots(layouts: LayoutResult[]): Map<string, Spot> {
  const map = new Map<string, Spot>();
  layouts.forEach((layout, page) => {
    for (const sys of layout.systems) {
      if (sys.hidden) continue;
      const tops = layout.staffTops(sys);
      const shown = tops.filter((_, i) => !sys.off?.[i]);
      if (!shown.length) continue;
      const top = Math.min(...shown) - 14;
      const bottom = Math.max(...shown) + STAFF_H + 14;
      for (const m of sys.measures) {
        for (const lane of m.lanes) {
          if (lane.part !== 0 || lane.voice !== 0) continue;
          for (const le of lane.events) map.set(`${m.index}:${le.ev.start}`, { page, x: le.x, top, bottom });
        }
      }
    }
  });
  return map;
}

/** The slice of a page of `pageW` x `pageH` that fills the video around `spot`: full width, as high as the video is. */
export function view(spot: Spot, pageW: number, pageH: number): { sx: number; sy: number; sw: number; sh: number } {
  const sw = pageW;
  const sh = Math.min(pageH, (pageW * VIDEO_H) / VIDEO_W);
  const centre = (spot.top + spot.bottom) / 2;
  const sy = Math.max(0, Math.min(pageH - sh, centre - sh / 2));
  return { sx: 0, sy, sw, sh };
}

/** Container and codecs the system can record, best first. */
export function pickFormat(): { mime: string; ext: "mp4" | "webm" } | null {
  const tries: [string, "mp4" | "webm"][] = [
    ["video/mp4;codecs=avc1.42E01E,mp4a.40.2", "mp4"],
    ["video/webm;codecs=vp9,opus", "webm"],
    ["video/webm;codecs=vp8,opus", "webm"],
    ["video/webm", "webm"],
  ];
  const found = tries.find(([mime]) => typeof MediaRecorder !== "undefined" && MediaRecorder.isTypeSupported(mime));
  return found ? { mime: found[0], ext: found[1] } : null;
}

/** An image drawn from SVG cannot reach the fonts of the page, so the music font travels inside each one. */
async function musicFont(): Promise<string> {
  const res = await fetch("/fonts/Bravura.woff2");
  if (!res.ok) throw new Error("No se pudo leer la fuente musical");
  const bytes = new Uint8Array(await res.arrayBuffer());
  let binary = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return `<style>@font-face{font-family:"Bravura";src:url(data:font/woff2;base64,${btoa(binary)}) format("woff2");}</style>`;
}
const withFont = (svg: string, font: string) => svg.replace(/(<svg[^>]*>)/, `$1${font}`);

const loadImage = (svg: string) =>
  new Promise<HTMLImageElement>((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("No se pudo dibujar una página"));
    img.src = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  });

export interface VideoOptions {
  banks: ArrayBuffer[];
  playback: Playback;
  format: { mime: string; ext: "mp4" | "webm" };
  progress: (text: string) => unknown;
  /** Resolves when the user cancels. */
  cancelled: () => boolean;
}

/** Record the piece. Returns the file's bytes, or null if it was cancelled. */
export async function recordVideo(score: Score, o: VideoOptions): Promise<ArrayBuffer | null> {
  const { svgs, layouts } = scorePages(score);
  const where = spots(layouts);
  const { timeline } = plan(score, o.playback, { from: 0, speed: 100, countIn: false });
  const audio = await renderAudio(o.banks, score, o.playback, async (done) => {
    await o.progress(`Generando el audio del vídeo… ${Math.round(done * 100)} %`);
    await new Promise((r) => setTimeout(r));
  });
  if (o.cancelled()) return null;
  const font = await musicFont();
  const images = await Promise.all(svgs.map((s) => loadImage(withFont(s, font))));
  const sizes = layouts.map((l) => ({ w: l.width, h: l.height }));

  const canvas = document.createElement("canvas");
  canvas.width = VIDEO_W;
  canvas.height = VIDEO_H;
  const g = canvas.getContext("2d")!;
  const audioCtx = new AudioContext({ sampleRate: SAMPLE_RATE });
  await audioCtx.resume();
  const buffer = audioCtx.createBuffer(2, audio[0].length, SAMPLE_RATE);
  buffer.getChannelData(0).set(audio[0]);
  buffer.getChannelData(1).set(audio[1]);
  const source = audioCtx.createBufferSource();
  source.buffer = buffer;
  const sink = audioCtx.createMediaStreamDestination();
  source.connect(sink);

  const stream = new MediaStream([...canvas.captureStream(FPS).getVideoTracks(), ...sink.stream.getAudioTracks()]);
  const recorder = new MediaRecorder(stream, { mimeType: o.format.mime, videoBitsPerSecond: 6_000_000, audioBitsPerSecond: 192_000 });
  const chunks: Blob[] = [];
  recorder.ondataavailable = (e) => e.data.size && chunks.push(e.data);
  const stopped = new Promise<void>((r) => (recorder.onstop = () => r()));

  const total = buffer.duration;
  let at = 0;
  /** The last spot at or before `t` seconds. */
  const spotAt = (t: number): Spot | undefined => {
    let k = -1;
    for (let i = 0; i < timeline.length && timeline[i].at <= t; i++) k = i;
    return where.get(timeline[Math.max(0, k)]?.key ?? "");
  };
  const draw = (t: number) => {
    g.fillStyle = "#fbfaf6";
    g.fillRect(0, 0, VIDEO_W, VIDEO_H);
    const s = spotAt(t) ?? [...where.values()][0];
    if (!s) return;
    const { w, h } = sizes[s.page];
    const v = view(s, w, h);
    g.drawImage(images[s.page], v.sx, v.sy, v.sw, v.sh, 0, 0, VIDEO_W, VIDEO_H);
    const k = VIDEO_W / v.sw;
    g.fillStyle = "rgba(47, 140, 255, 0.35)";
    g.fillRect((s.x - 3) * k, (s.top - v.sy) * k, 14 * k, (s.bottom - s.top) * k);
  };

  draw(0);
  recorder.start(500);
  const started = performance.now();
  const startAudio = started + LEAD * 1000;
  let playing = false;
  await new Promise<void>((done) => {
    const tick = () => {
      const now = performance.now();
      if (!playing && now >= startAudio) {
        source.start();
        playing = true;
      }
      at = Math.max(0, (now - startAudio) / 1000);
      draw(at);
      void o.progress(`Grabando el vídeo… ${Math.min(Math.round(at), Math.round(total))} de ${Math.round(total)} s (Esc cancela)`);
      if (o.cancelled() || at >= total + 0.4) done();
      else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  recorder.stop();
  source.stop?.();
  await stopped;
  void audioCtx.close();
  images.forEach((i) => URL.revokeObjectURL(i.src));
  if (o.cancelled()) return null;
  return new Blob(chunks, { type: o.format.mime }).arrayBuffer();
}
