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
  if (!m) throw new Error(`Atajo no válido: «${s}»`);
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

export function createRegistry(commands: Command[]) {
  const byId = new Map<string, Command>();
  const byChord = new Map<string, Command>();
  for (const c of commands) {
    if (byId.has(c.id)) throw new Error(`Orden repetida: ${c.id}`);
    byId.set(c.id, c);
    for (const k of c.keys ?? []) {
      const ch = parseShortcut(k);
      const other = byChord.get(ch);
      if (other) throw new Error(`El atajo ${k} está en dos órdenes: ${other.id} y ${c.id}`);
      byChord.set(ch, c);
    }
  }
  return {
    all: () => [...byId.values()],
    get(id: string): Command {
      const c = byId.get(id);
      if (!c) throw new Error(`Orden desconocida: ${id}`);
      return c;
    },
    /** Command bound to a key press, if any. */
    match(e: KeyPress): Command | undefined {
      for (const ch of chordsFor(e)) {
        const c = byChord.get(ch);
        if (c) return c;
      }
      return undefined;
    },
  };
}

export type Registry = ReturnType<typeof createRegistry>;
