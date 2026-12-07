/** Which palettes the left panel shows and in what order, plus the user's own favourites.
 *  Pure (no UI), so `tests/paletteLayout.test.ts` can run it with plain Node. */

export interface PaletteLayout {
  /** Palettes the user hid. */
  hidden: string[];
  /** Names in the order the user wants; palettes not listed keep their place after them. */
  order: string[];
  /** Command ids pinned to «Mis favoritos». */
  favorites: string[];
}

export const emptyLayout = (): PaletteLayout => ({ hidden: [], order: [], favorites: [] });

/** Ready-made workspaces: the palettes each one shows (`null`: all of them). */
export const WORKSPACES: { name: string; shows: string[] | null }[] = [
  { name: "Avanzado", shows: null },
  { name: "Básico", shows: ["Mis favoritos", "Claves", "Armaduras", "Indicaciones de compás", "Barras de compás", "Alteraciones", "Dinámicas", "Articulaciones", "Líneas", "Texto", "Repeticiones y saltos"] },
  { name: "Guitarra", shows: ["Mis favoritos", "Tablatura", "Texto", "Dinámicas", "Articulaciones", "Líneas", "Repeticiones y saltos", "Armaduras", "Indicaciones de compás", "Barras de compás"] },
  { name: "Batería", shows: ["Mis favoritos", "Batería", "Dinámicas", "Articulaciones", "Indicaciones de compás", "Barras de compás", "Repeticiones y saltos", "Texto"] },
];

/** Palettes to show, in order, from all that exist. */
export function arrange(all: string[], layout: PaletteLayout): string[] {
  const rank = (n: string) => {
    const i = layout.order.indexOf(n);
    return i < 0 ? layout.order.length + all.indexOf(n) : i;
  };
  return all.filter((n) => !layout.hidden.includes(n)).sort((a, b) => rank(a) - rank(b));
}

/** The layout of a ready-made workspace (keeps the favourites and the order). */
export function workspaceLayout(name: string, all: string[], keep: PaletteLayout): PaletteLayout {
  const w = WORKSPACES.find((x) => x.name === name);
  const shows = w?.shows;
  return { ...keep, hidden: shows ? all.filter((n) => !shows.includes(n)) : [] };
}

/** Name of the workspace whose palettes are exactly the ones shown, or "Personalizado". */
export function currentWorkspace(all: string[], layout: PaletteLayout): string {
  const shown = new Set(arrange(all, layout));
  for (const w of WORKSPACES) {
    const want = new Set(w.shows ?? all);
    const sameSet = [...want].filter((n) => all.includes(n)).every((n) => shown.has(n)) && [...shown].every((n) => want.has(n));
    if (sameSet) return w.name;
  }
  return "Personalizado";
}

/** Move a palette one place up or down among the ones shown. */
export function move(all: string[], layout: PaletteLayout, name: string, by: -1 | 1): PaletteLayout {
  const list = arrange(all, layout);
  const i = list.indexOf(name);
  const j = i + by;
  if (i < 0 || j < 0 || j >= list.length) return layout;
  [list[i], list[j]] = [list[j], list[i]];
  return { ...layout, order: [...list, ...layout.hidden] };
}

export const toggleHidden = (layout: PaletteLayout, name: string): PaletteLayout => ({ ...layout, hidden: layout.hidden.includes(name) ? layout.hidden.filter((n) => n !== name) : [...layout.hidden, name] });
export const toggleFavorite = (layout: PaletteLayout, id: string): PaletteLayout => ({ ...layout, favorites: layout.favorites.includes(id) ? layout.favorites.filter((n) => n !== id) : [...layout.favorites, id] });

export function parseLayout(text: string | null): PaletteLayout {
  try {
    const v = JSON.parse(text ?? "{}");
    const list = (x: unknown) => (Array.isArray(x) ? x.filter((s): s is string => typeof s === "string") : []);
    return { hidden: list(v.hidden), order: list(v.order), favorites: list(v.favorites) };
  } catch {
    return emptyLayout();
  }
}
