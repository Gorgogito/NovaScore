// Splitting a laid-out score over A4 pages. A system taller than a page (many instruments) makes the whole score be
// laid out on a bigger page, which the PDF shrinks to A4: smaller staves instead of staves cut off.
import type { LayoutResult, LSystem } from "./layout";

/** A4 proportions at the layout's 1000-unit page width. */
export const PAGE_W = 1000;
const PAGE_H = 1414;
const FIRST_TOP = 110; // matches layout TOP (title area on page one)
const NEXT_TOP = 80;
const BOTTOM = 70;

/** Width to lay the score out with so that one system fits on a page, given the distance between systems. */
export const pageWidthFor = (pitch: number) => Math.ceil(PAGE_W * Math.max(1, (FIRST_TOP + pitch) / PAGE_H));

/** Distance between the tops of two consecutive systems (also known when there is only one). */
export const systemPitch = (layout: LayoutResult) => (layout.systems.length ? (layout.height - FIRST_TOP) / layout.systems.length : 0);

/** Split the systems of a laid-out score over pages of A4 proportions, as wide as the layout. */
export function paginate(layout: LayoutResult): LayoutResult[] {
  const sys = layout.systems;
  const height = Math.round((PAGE_H * layout.width) / PAGE_W);
  const pitch = systemPitch(layout) || 200;
  const heightOf = (top: number) => height - BOTTOM - top;
  const perPage = (top: number) => Math.max(1, Math.floor((heightOf(top) + 70) / pitch));
  const pages: LayoutResult[] = [];
  let i = 0;
  while (i < sys.length || pages.length === 0) {
    const top = pages.length === 0 ? FIRST_TOP : NEXT_TOP;
    const n = perPage(top);
    // Every page keeps all the systems, so a slur, hairpin, octave line or tie that starts on one page and ends on
    // another still knows where its ends are; the systems of other pages are hidden and sit far outside the page.
    const from = i;
    const all: LSystem[] = sys.map((s, idx) =>
      idx >= from && idx < from + n ? { ...s, top: top + (idx - from) * pitch } : { ...s, hidden: true, top: (idx < from ? -1 : 1) * 100000 + idx * pitch },
    );
    pages.push({ width: layout.width, height, systems: all, staffTops: layout.staffTops, tabDy: layout.tabDy });
    i += n;
  }
  return pages;
}
