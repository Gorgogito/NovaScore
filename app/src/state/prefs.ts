/** Preferences kept between sessions: the colour theme and the keyboard shortcuts the user changed. */
import { createSignal } from "solid-js";
import type { Registry } from "../commands";

export type Theme = "dark" | "light" | "system";
const THEME_KEY = "novascore.theme";
const KEYS_KEY = "novascore.keys";

const readTheme = (): Theme => {
  const t = localStorage.getItem(THEME_KEY);
  return t === "light" || t === "system" ? t : "dark";
};

export function createPrefs() {
  const [theme, setThemeSignal] = createSignal<Theme>(readTheme());
  const query = window.matchMedia?.("(prefers-color-scheme: light)");
  const apply = () => {
    const light = theme() === "light" || (theme() === "system" && !!query?.matches);
    document.documentElement.dataset.theme = light ? "light" : "dark";
  };
  query?.addEventListener?.("change", apply);
  apply();
  /** Bumped when shortcuts change, so menus and tooltips redraw. */
  const [keysVersion, setKeysVersion] = createSignal(0);
  return {
    theme,
    setTheme(t: Theme) {
      localStorage.setItem(THEME_KEY, t);
      setThemeSignal(t);
      apply();
    },
    track: () => void keysVersion(),
    /** Called by the registry when a shortcut changed: redraw and save what differs from the defaults. */
    notify(registry: () => Registry | undefined) {
      return () => {
        setKeysVersion((v) => v + 1);
        const r = registry();
        if (r) localStorage.setItem(KEYS_KEY, JSON.stringify(r.overrides()));
      };
    },
    loadKeys(registry: Registry) {
      try {
        registry.load(JSON.parse(localStorage.getItem(KEYS_KEY) ?? "{}"));
      } catch {
        /* a damaged setting is ignored: the defaults stay */
      }
    },
  };
}
export type Prefs = ReturnType<typeof createPrefs>;
