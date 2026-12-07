/** Controls of the toolbars and palettes: text, symbol, state and action all come from a command. */
import { For, JSX } from "solid-js";
import { buttonTextOf, displayShortcut, labelOf, Registry } from "../commands";
import { commandIcon } from "./icons";

export function createCommandControls(registry: Registry) {
  /** A button showing the command's symbol, or its text when it has none (`text` forces the text). */
  const Cell = (props: { id: string; class?: string; text?: boolean; children?: JSX.Element }) => {
    const c = registry.get(props.id);
    const tip = () => c.title ?? labelOf(c) + (registry.keysOf(c).length ? ` (${displayShortcut(registry.keysOf(c)[0])})` : "");
    return (
      <button class={`cell ${props.class ?? ""}`} data-command={c.id} classList={{ on: !!c.checked?.() }} title={tip()} aria-label={labelOf(c)} disabled={c.enabled ? !c.enabled() : false} onClick={() => void c.run()}>
        {props.children ?? (props.text ? labelOf(c) : (commandIcon(c.id) ?? buttonTextOf(c)))}
      </button>
    );
  };
  const Cells = (props: { ids: string[]; class?: string; text?: boolean }) => <For each={props.ids}>{(id) => <Cell id={id} class={props.class} text={props.text} />}</For>;
  /** A drop-down that runs the chosen command and goes back to its heading. */
  const Menu = (props: { heading: string; title: string; ids: string[]; class?: string }) => (
    <select
      class={props.class}
      title={props.title}
      value=""
      onChange={(e) => {
        const id = e.currentTarget.value;
        e.currentTarget.value = "";
        // the select must not keep the keyboard: the next key belongs to the score
        e.currentTarget.blur();
        if (id) void registry.get(id).run();
      }}
    >
      <option value="">{props.heading}</option>
      <For each={props.ids}>
        {(id) => {
          const c = registry.get(id);
          return <option value={id}>{labelOf(c)}{registry.keysOf(c).length ? ` (${displayShortcut(registry.keysOf(c)[0])})` : ""}</option>;
        }}
      </For>
    </select>
  );
  return { Cell, Cells, Menu };
}
