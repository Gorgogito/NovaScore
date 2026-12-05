// How each kind of text is drawn: NovaScore's usual look, changed by the style of the score and by what was set on one
// element. Also the macros of headers and footers. See `nova-core/src/style.rs`.
import type { Adjust, Score, StyleKind } from "./types";

interface Base {
  label: string;
  /** Usual size in layout units, and the points it stands for (MuseScore's size for that kind of text). */
  size: number;
  points: number;
  bold?: number;
  italic?: boolean;
  face: string;
}

const SERIF = "Georgia, serif";

export const TEXT_KINDS: Record<StyleKind, Base> = {
  title: { label: "Título", size: 26, points: 22, bold: 600, face: SERIF },
  subtitle: { label: "Subtítulo", size: 16, points: 14, face: SERIF },
  composer: { label: "Compositor", size: 13, points: 10, face: SERIF },
  lyricist: { label: "Letrista", size: 13, points: 10, face: SERIF },
  staff: { label: "Texto de pentagrama", size: 13, points: 10, italic: true, face: "serif" },
  system: { label: "Texto de sistema", size: 14, points: 10, bold: 700, face: "serif" },
  expression: { label: "Texto de expresión", size: 13, points: 10, italic: true, face: "serif" },
  rehearsal: { label: "Marcas de ensayo", size: 14, points: 14, bold: 700, face: "serif" },
  chord: { label: "Cifrado de acordes", size: 13, points: 10, bold: 600, face: "system-ui" },
  frame: { label: "Marcos de texto", size: 14, points: 10, face: "serif" },
  header: { label: "Encabezado", size: 11, points: 9, face: "system-ui" },
  footer: { label: "Pie de página", size: 11, points: 9, face: "system-ui" },
};

export interface Font {
  size: number;
  weight: number;
  italic: boolean;
  face: string;
}

export function fontOf(score: Score, kind: StyleKind, how?: Adjust): Font {
  const base = TEXT_KINDS[kind];
  const style = score.text_styles?.[kind];
  const points = how?.size || style?.size;
  const bold = how?.bold ?? style?.bold;
  return {
    size: points ? Math.round((base.size * points * 10) / base.points) / 10 : base.size,
    weight: bold === undefined ? (base.bold ?? 400) : bold ? 700 : 400,
    italic: how?.italic ?? style?.italic ?? !!base.italic,
    face: style?.face ? `"${style.face}", serif` : base.face,
  };
}

/** The SVG attributes of a font. */
export function textAttrs(score: Score, kind: StyleKind, how?: Adjust) {
  const f = fontOf(score, kind, how);
  return { "font-size": String(f.size), "font-weight": String(f.weight), "font-style": f.italic ? ("italic" as const) : ("normal" as const), "font-family": f.face };
}

/** How much wider and taller than usual a text is, for the room it needs. */
export const textScale = (score: Score, kind: StyleKind, how?: Adjust) => fontOf(score, kind, how).size / TEXT_KINDS[kind].size;

/** A header or footer on page `page` (from 1) of `pages`. */
export function expand(text: string, score: Score, page: number, pages: number): string {
  const tags: Record<string, string> = { workTitle: score.title, subtitle: score.subtitle ?? "", composer: score.composer, lyricist: score.lyricist ?? "", copyright: score.copyright ?? "" };
  return text.replace(/\$\$|\$:(\w+):|\$([pPnCc])/g, (all, tag: string | undefined, code: string | undefined) => {
    if (all === "$$") return "$";
    if (tag !== undefined) return tags[tag] ?? "";
    if (code === "p") return page > 1 ? String(page) : "";
    if (code === "P") return String(page);
    if (code === "n") return String(pages);
    if (code === "C") return page === 1 ? (score.copyright ?? "") : "";
    return score.copyright ?? "";
  });
}
