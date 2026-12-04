// A score laid out for its page: the layout and the page it goes on (bigger when a system would not fit).
import { layoutScore, type LayoutOptions, type LayoutResult } from "./layout";
import { pageGeometry, pageWidthFor, systemPitch, widened, type PageGeometry } from "./paginate";
import type { Score } from "./types";

export function layoutOnPage(score: Score, opts: LayoutOptions = {}): { layout: LayoutResult; page: PageGeometry } {
  let page = pageGeometry(score.page);
  let layout = layoutScore(score, page.width, opts);
  const width = pageWidthFor(systemPitch(layout), page);
  if (width > page.width) {
    page = widened(page, width);
    layout = layoutScore(score, width, opts);
  }
  return { layout, page };
}
