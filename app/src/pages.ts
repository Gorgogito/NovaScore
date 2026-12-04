// A score laid out for its page: the layout and the page it goes on (bigger when a system would not fit).
import { engrave } from "./engrave";
import { layoutScore, type LayoutOptions, type LayoutResult } from "./layout";
import { pageGeometry, pageWidthFor, tallest, widened, type PageGeometry } from "./paginate";
import type { Score } from "./types";

/** The score laid out with its marks clear of each other. */
export const layoutEngraved = (score: Score, width?: number, opts: LayoutOptions = {}): LayoutResult => engrave(score, layoutScore(score, width, opts));

export function layoutOnPage(score: Score, opts: LayoutOptions = {}): { layout: LayoutResult; page: PageGeometry } {
  let page = pageGeometry(score.page);
  let layout = layoutEngraved(score, page.width, opts);
  const width = pageWidthFor(tallest(layout), page);
  if (width > page.width) {
    page = widened(page, width);
    layout = layoutEngraved(score, width, opts);
  }
  return { layout, page };
}
