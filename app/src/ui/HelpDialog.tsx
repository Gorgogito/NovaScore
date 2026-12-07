/** Keyboard shortcuts (read from the command registry) and "about". */
import { For, Show } from "solid-js";
import type { Help } from "../appCommands";
import { displayShortcut, labelOf, Registry } from "../commands";

export function HelpDialog(props: { registry: Registry; help: Help | null; onClose: () => void }) {
  /** Commands with a shortcut; the 14 letter entries are summed up in two lines. */
  const rows = () => [
    ["Escribir una nota", "A – G"],
    ["Añadir una nota al acorde", "Mayús+A – G"],
    ...props.registry.all().filter((c) => props.registry.keysOf(c).length && !/^note\.(enter|chord)\./.test(c.id)).map((c) => [labelOf(c), props.registry.keysOf(c).map(displayShortcut).join("  ·  ")]),
  ];
  return (
    <Show when={props.help}>
      <div class="modal top" onClick={(e) => { if (e.target === e.currentTarget) props.onClose(); }}>
        <div class="dialog help">
          <Show
            when={props.help === "shortcuts"}
            fallback={<><h2>NovaScore</h2><p>Editor de partituras libre (GPL-3.0-or-later), con interfaz inspirada en MuseScore Studio y asistencia local.</p></>}
          >
            <h2>Atajos de teclado</h2>
            <table>
              <tbody>
                <For each={rows()}>{([name, keys]) => <tr><td>{name}</td><td class="keys">{keys}</td></tr>}</For>
              </tbody>
            </table>
          </Show>
          <div class="actions"><button class="primary" onClick={props.onClose}>Cerrar</button></div>
        </div>
      </div>
    </Show>
  );
}
