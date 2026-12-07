/** Preferences: colour theme and keyboard shortcuts (click a shortcut, press the new keys). */
import { createMemo, createSignal, For, Show } from "solid-js";
import { Command, displayShortcut, labelOf, Registry, shortcutOf } from "../commands";
import type { Prefs, Theme } from "../state/prefs";

const THEMES: [Theme, string][] = [["dark", "Oscuro"], ["light", "Claro"], ["system", "Como el sistema"]];

export function PreferencesDialog(props: { registry: Registry; prefs: Prefs; open: boolean; onClose: () => void }) {
  const [filter, setFilter] = createSignal("");
  /** Command waiting for its new shortcut. */
  const [capture, setCapture] = createSignal<Command | null>(null);
  const [notice, setNotice] = createSignal("");
  const rows = createMemo(() => {
    props.prefs.track();
    const q = filter().trim().toLowerCase();
    return props.registry.all().filter((c) => !/^note\.(enter|chord)\./.test(c.id) && (!q || labelOf(c).toLowerCase().includes(q) || props.registry.keysOf(c).some((k) => displayShortcut(k).toLowerCase().includes(q))));
  });
  const keysOf = (c: Command) => (props.prefs.track(), props.registry.keysOf(c));
  const onKey = (e: KeyboardEvent, c: Command) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      setCapture(null);
      return;
    }
    const s = shortcutOf(e);
    if (!s) return;
    const lost = props.registry.setKeys(c.id, [s]);
    setNotice(lost.length ? `«${displayShortcut(s)}» lo tenía «${lost.map(labelOf).join("», «")}»: se lo quité.` : "");
    setCapture(null);
  };
  return (
    <Show when={props.open}>
      <div class="modal top" onClick={(e) => { if (e.target === e.currentTarget) props.onClose(); }}>
        <div class="dialog prefs" role="dialog" aria-label="Preferencias">
          <h2>Preferencias</h2>
          <label>Tema de colores
            <select value={props.prefs.theme()} onChange={(e) => props.prefs.setTheme(e.currentTarget.value as Theme)}>
              <For each={THEMES}>{([v, name]) => <option value={v}>{name}</option>}</For>
            </select>
          </label>
          <h3>Atajos de teclado</h3>
          <input class="prefs-filter" placeholder="Buscar una orden o un atajo…" value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} />
          <div class="prefs-keys">
            <table>
              <tbody>
                <For each={rows()}>
                  {(c) => (
                    <tr data-command={c.id}>
                      <td>{labelOf(c)}</td>
                      <td class="keys">
                        <Show when={capture() === c} fallback={<button class="keybtn" title="Pulsa para cambiar el atajo" onClick={() => { setNotice(""); setCapture(c); }}>{keysOf(c).length ? keysOf(c).map(displayShortcut).join("  ·  ") : "—"}</button>}>
                          <button class="keybtn capturing" ref={(el) => setTimeout(() => el.focus())} onKeyDown={(e) => onKey(e, c)} onBlur={() => setCapture(null)}>Pulsa las teclas…</button>
                        </Show>
                      </td>
                      <td>
                        <Show when={keysOf(c).join("|") !== props.registry.defaultKeys(c.id).join("|")}>
                          <button class="keybtn" title="Volver al atajo de fábrica" onClick={() => { props.registry.reset(c.id); setNotice(""); }}>↺</button>
                        </Show>
                      </td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
          <Show when={notice()}><p class="prefs-notice">{notice()}</p></Show>
          <div class="actions">
            <button onClick={() => { props.registry.reset(); setNotice("Todos los atajos vuelven a los de fábrica."); }}>Restablecer todos los atajos</button>
            <button class="primary" onClick={props.onClose}>Cerrar</button>
          </div>
        </div>
      </div>
    </Show>
  );
}
