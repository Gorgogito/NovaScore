import { render } from "solid-js/web";
import type { LayoutOptions, LayoutResult } from "./layout";
import { layoutOnPage } from "./pages";
import { paginate, type PageGeometry } from "./paginate";
import { ScoreView } from "./ScoreView";
import { displayScore, type Score } from "./types";

// The SVG uses CSS variables for colours; the PDF converter needs literal values.
const COLORS: Record<string, string> = {
  "var(--ink)": "#1d1d1f",
  "var(--ink-dim)": "#77777c",
  "var(--accent)": "#1d1d1f",
  "var(--play)": "#1d1d1f",
};

/** Render each page offscreen with the real score view and return standalone SVG strings. */
export const scoreToSvgPages = (realScore: Score, opts: LayoutOptions = {}): string[] => scorePages(realScore, opts).svgs;

/** The same pages with their layouts (where everything is), for what needs to know, like the video. */
export function scorePages(realScore: Score, opts: LayoutOptions = {}): { svgs: string[]; layouts: LayoutResult[]; page: PageGeometry } {
  const score = displayScore(realScore);
  const { layout: laid, page } = layoutOnPage(score, opts);
  const pages = paginate(laid, page);
  const host = document.createElement("div");
  host.style.cssText = "position:fixed;left:-99999px;top:0;visibility:hidden";
  document.body.appendChild(host);
  try {
    const svgs = pages.map((layout, i) => {
      let svg = "";
      const dispose = render(
        () => (
          <ScoreView
            score={score}
            layout={layout}
            cursor={{ part: -1, voice: -1, m: -1, start: -1 }}
            playing={null}
            inputMode={false}
            onPick={() => {}}
            printMode
            showTitle={i === 0}
            footer={pages.length > 1 ? `${score.title} — ${i + 1}/${pages.length}` : undefined}
            pageNumber={[i + 1, pages.length]}
          />
        ),
        host,
      );
      const el = host.querySelector("svg");
      if (el) svg = new XMLSerializer().serializeToString(el);
      dispose();
      host.textContent = "";
      for (const [k, v] of Object.entries(COLORS)) svg = svg.split(k).join(v);
      return svg;
    });
    return { svgs, layouts: pages, page };
  } finally {
    host.remove();
  }
}
