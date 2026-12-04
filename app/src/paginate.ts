// Page geometry and the splitting of a laid-out score over pages. A system taller than a page (many instruments)
// makes the whole score be laid out on a bigger page, which the PDF shrinks to its size: smaller staves instead of
// staves cut off.
import type { LayoutResult, LSystem } from "./layout";
import type { PageSetup } from "./types";

/** The page in layout units (10 units are a staff space). */
export interface PageGeometry {
  width: number;
  height: number;
  left: number;
  right: number;
  /** Top staff line of the first system of the first page (the title goes above) and of the later pages. */
  firstTop: number;
  nextTop: number;
  bottom: number;
}

/** A4 proportions at 1000 units wide: what a score without a page setup gets. */
export const DEFAULT_PAGE: PageGeometry = { width: 1000, height: 1414, left: 30, right: 30, firstTop: 110, nextTop: 80, bottom: 70 };

/** Room kept above the first staff of a page and below the last system, on top of the margins; and for the title. */
const HEAD = 50;
const FOOT = 40;
const TITLE = 30;
/** Space between two systems, and between two pages on screen. */
const SYSTEM_GAP = 70;
export const PAGE_GAP = 30;

/** The setup that draws exactly like `DEFAULT_PAGE` (hundredths of a millimetre). */
export const DEFAULT_SETUP: PageSetup = { width: 21000, height: 29700, left: 630, right: 630, top: 630, bottom: 630, space: 210 };

export function pageGeometry(setup?: PageSetup): PageGeometry {
  if (!setup) return DEFAULT_PAGE;
  const u = (v: number) => Math.round((v / setup.space) * 10);
  const nextTop = u(setup.top) + HEAD;
  return { width: u(setup.width), height: u(setup.height), left: u(setup.left), right: u(setup.right), firstTop: nextTop + TITLE, nextTop, bottom: u(setup.bottom) + FOOT };
}

/** Width to lay the score out with so that one system fits on a page, given the distance between systems. */
export const pageWidthFor = (pitch: number, page: PageGeometry = DEFAULT_PAGE) => Math.ceil(page.width * Math.max(1, (page.firstTop + pitch) / page.height));

/** The same page, scaled to another width (the margins stay as they are). */
export const widened = (page: PageGeometry, width: number): PageGeometry => ({ ...page, width, height: Math.round((page.height * width) / page.width) });

/** Distance between the tops of two consecutive systems (also known when there is only one). */
export const systemPitch = (layout: LayoutResult) => (layout.systems.length ? (layout.height - (layout.top ?? DEFAULT_PAGE.firstTop)) / layout.systems.length : 0);

/** Which systems `[from, to)` go on each page: as many as fit, ending earlier at a page break. */
export function pageRanges(layout: LayoutResult, page: PageGeometry): [number, number][] {
  const sys = layout.systems;
  const pitch = systemPitch(layout) || 200;
  const out: [number, number][] = [];
  let from = 0;
  while (from < sys.length || !out.length) {
    const top = out.length ? page.nextTop : page.firstTop;
    const fit = Math.max(1, Math.floor((page.height - page.bottom - top + SYSTEM_GAP) / pitch));
    let to = Math.min(sys.length, from + fit);
    const forced = sys.slice(from, to).findIndex((s) => s.pageBreak);
    if (forced >= 0) to = from + forced + 1;
    out.push([from, to]);
    if (to <= from) break;
    from = to;
  }
  return out;
}

const standard = (layout: LayoutResult) => widened(DEFAULT_PAGE, layout.width);

/** Split the systems of a laid-out score over pages, as wide as the layout. */
export function paginate(layout: LayoutResult, page: PageGeometry = standard(layout)): LayoutResult[] {
  const pitch = systemPitch(layout) || 200;
  return pageRanges(layout, page).map(([from, to], n) => {
    const top = n === 0 ? page.firstTop : page.nextTop;
    // Every page keeps all the systems, so a slur, hairpin, octave line or tie that starts on one page and ends on
    // another still knows where its ends are; the systems of other pages are hidden and sit far outside the page.
    const all: LSystem[] = layout.systems.map((s, i) =>
      i >= from && i < to ? { ...s, top: top + (i - from) * pitch } : { ...s, hidden: true, top: (i < from ? -1 : 1) * 100000 + i * pitch },
    );
    return { ...layout, height: page.height, systems: all, pages: undefined };
  });
}

/** One tall layout with the pages one under another, as the screen shows them. */
export function stackPages(layout: LayoutResult, page: PageGeometry): LayoutResult {
  const pitch = systemPitch(layout) || 200;
  const ranges = pageRanges(layout, page);
  const yOf = (n: number) => n * (page.height + PAGE_GAP);
  const systems = layout.systems.slice();
  ranges.forEach(([from, to], n) => {
    for (let i = from; i < to; i++) systems[i] = { ...systems[i], top: yOf(n) + (n ? page.nextTop : page.firstTop) + (i - from) * pitch };
  });
  return { ...layout, systems, height: yOf(ranges.length) - PAGE_GAP, pages: ranges.map((_, n) => ({ y: yOf(n), height: page.height })) };
}
