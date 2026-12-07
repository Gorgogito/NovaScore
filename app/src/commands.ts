/** Registry of every action of the app. Menus, toolbar buttons, drop-downs and keyboard shortcuts all come from it.
 *  No UI code here, so `tests/commands.test.ts` can run it with plain Node. */

export interface Command {
  id: string;
  /** Text in menus and drop-downs. */
  label: string | (() => string);
  /** Text on a toolbar button, when it differs from `label`. */
  button?: string | (() => string);
  /** Tooltip. */
  title?: string;
  /** Shortcuts such as "Ctrl+Alt+1", "Shift+S", "ArrowUp", "Space"; the first one is shown in menus. */
  keys?: string[];
  run: () => unknown;
  /** Pressed button / ticked menu item. */
  checked?: () => boolean;
  enabled?: () => boolean;
  /** Menu entries that only exist sometimes (the recent files). */
  visible?: () => boolean;
}

export interface KeyPress {
  key: string;
  ctrlKey?: boolean;
  metaKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
}

const text = (v: string | (() => string)) => (typeof v === "function" ? v() : v);
export const labelOf = (c: Command) => text(c.label);
export const buttonTextOf = (c: Command) => text(c.button ?? c.label);

const chord = (key: string, ctrl: boolean, alt: boolean, shift: boolean) => `${ctrl ? "ctrl+" : ""}${alt ? "alt+" : ""}${shift ? "shift+" : ""}${key}`;

/** Canonical form of a shortcut written in a command. */
export function parseShortcut(s: string): string {
  const m = /^((?:(?:Ctrl|Alt|Shift)\+)*)(.+)$/s.exec(s);
  if (!m || (m[2].length > 1 && m[2].includes("+"))) throw new Error(`Atajo no válido: «${s}»`);
  const mods = m[1];
  return chord(m[2].toLowerCase(), mods.includes("Ctrl+"), mods.includes("Alt+"), mods.includes("Shift+"));
}

/** Chords a key press may stand for, most specific first. A shortcut written without Shift (or without Alt, with
 *  Ctrl) also answers with it held, unless another command claims that exact chord. Alt without Ctrl only makes a
 *  shortcut with the arrows (it types nothing), and then only for a command that asks for exactly that. */
export function chordsFor(e: KeyPress): string[] {
  const key = e.key === " " ? "space" : e.key.toLowerCase();
  const ctrl = !!(e.ctrlKey || e.metaKey);
  const alt = !!e.altKey;
  const shift = !!e.shiftKey;
  if (alt && !ctrl) return key.startsWith("arrow") ? [chord(key, false, true, shift)] : [];
  const list = [chord(key, ctrl, alt, shift), chord(key, ctrl, alt, false), chord(key, ctrl, false, shift), chord(key, ctrl, false, false)];
  return [...new Set(list)];
}

const DISPLAY: Record<string, string> = { Shift: "Mayús", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→", Space: "Espacio", Delete: "Supr", Backspace: "Retroceso", Escape: "Esc", Home: "Inicio", End: "Fin" };

/** A shortcut as the user reads it. */
export const displayShortcut = (s: string) => s.replace(/Shift(?=\+)|Arrow(Up|Down|Left|Right)|Space|Delete|Backspace|Escape|Home|End/g, (w) => DISPLAY[w]);

export interface RegistryOptions {
  track?: () => void;
  notify?: () => void;
}

export function createRegistry(commands: Command[], opts: RegistryOptions = {}) {
  const byId = new Map<string, Command>();
  let byChord = new Map<string, Command>();
  const defaults = new Map<string, string[]>();
  const rebuild = (strict: boolean) => {
    byChord = new Map();
    for (const c of byId.values()) {
      for (const k of c.keys ?? []) {
        const ch = parseShortcut(k);
        const other = byChord.get(ch);
        if (other) {
          if (strict) throw new Error(`El atajo ${k} está en dos órdenes: ${other.id} y ${c.id}`);
          continue;
        }
        byChord.set(ch, c);
      }
    }
  };
  for (const c of commands) {
    if (byId.has(c.id)) throw new Error(`Orden repetida: ${c.id}`);
    byId.set(c.id, c);
    defaults.set(c.id, [...(c.keys ?? [])]);
  }
  rebuild(true);
  const get = (id: string): Command => {
    const c = byId.get(id);
    if (!c) throw new Error(`Orden desconocida: ${id}`);
    return c;
  };
  const apply = (id: string, keys: string[]) => {
    const c = get(id);
    c.keys = keys.length ? keys : undefined;
  };
  return {
    all: () => [...byId.values()],
    get,
    /** Command bound to a key press, if any. */
    match(e: KeyPress): Command | undefined {
      for (const ch of chordsFor(e)) {
        const c = byChord.get(ch);
        if (c) return c;
      }
      return undefined;
    },
    /** Shortcuts of a command now (reactive when `track` reads a signal). */
    keysOf(c: Command): string[] {
      opts.track?.();
      return c.keys ?? [];
    },
    defaultKeys: (id: string) => defaults.get(id) ?? [],
    /** Command that already has this exact shortcut, other than `id`. */
    owner(shortcut: string, id: string): Command | undefined {
      const c = byChord.get(parseShortcut(shortcut));
      return c && c.id !== id ? c : undefined;
    },
    /** Give a command new shortcuts; a command that held one of them loses it. Returns the commands that lost shortcuts. */
    setKeys(id: string, keys: string[]): Command[] {
      const lost: Command[] = [];
      const wanted = new Set(keys.map(parseShortcut));
      for (const c of byId.values()) {
        if (c.id === id || !c.keys) continue;
        const left = c.keys.filter((k) => !wanted.has(parseShortcut(k)));
        if (left.length !== c.keys.length) {
          apply(c.id, left);
          lost.push(c);
        }
      }
      apply(id, keys);
      rebuild(false);
      opts.notify?.();
      return lost;
    },
    /** Back to the shortcuts the app ships with, for one command or all. */
    reset(id?: string) {
      for (const c of byId.values()) if (!id || c.id === id) apply(c.id, defaults.get(c.id) ?? []);
      rebuild(false);
      opts.notify?.();
    },
    /** What differs from the defaults (the thing that is saved). */
    overrides(): Record<string, string[]> {
      const out: Record<string, string[]> = {};
      for (const c of byId.values()) {
        const now = c.keys ?? [];
        const was = defaults.get(c.id) ?? [];
        if (now.join("|") !== was.join("|")) out[c.id] = now;
      }
      return out;
    },
    /** Apply saved shortcuts; unknown commands and unreadable shortcuts are ignored. */
    load(saved: Record<string, string[]>) {
      for (const [id, keys] of Object.entries(saved)) {
        if (!byId.has(id) || !Array.isArray(keys)) continue;
        try {
          keys.forEach(parseShortcut);
        } catch {
          continue;
        }
        const c = get(id);
        c.keys = keys.length ? keys : undefined;
      }
      rebuild(false);
      opts.notify?.();
    },
  };
}

export type Registry = ReturnType<typeof createRegistry>;

/** A key press as a shortcut written the way commands write them ("Ctrl+Shift+F"); undefined for a lone modifier. */
export function shortcutOf(e: KeyPress): string | undefined {
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "Dead", "CapsLock"].includes(e.key)) return undefined;
  const key = e.key === " " ? "Space" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return `${e.ctrlKey || e.metaKey ? "Ctrl+" : ""}${e.altKey ? "Alt+" : ""}${e.shiftKey ? "Shift+" : ""}${key}`;
}
