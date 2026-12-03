/** Toolbar controls that take their text, state and action from a command. */
import { For } from "solid-js";
import { buttonTextOf, labelOf, Registry } from "../commands";

export function createCommandControls(registry: Registry) {
  const Button = (props: { id: string; class?: string }) => {
    const c = registry.get(props.id);
    return (
      <button class={props.class} classList={{ on: !!c.checked?.() }} title={c.title} disabled={c.enabled ? !c.enabled() : false} onClick={() => void c.run()}>
        {buttonTextOf(c)}
      </button>
    );
  };
  const Buttons = (props: { ids: string[]; class?: string }) => <For each={props.ids}>{(id) => <Button id={id} class={props.class} />}</For>;
  /** A drop-down that runs the chosen command and goes back to its heading. */
  const Menu = (props: { heading: string; title: string; ids: string[]; class?: string }) => (
    <select
      class={props.class ?? "assist-select"}
      title={props.title}
      value=""
      onChange={(e) => {
        const id = e.currentTarget.value;
        e.currentTarget.value = "";
        if (id) void registry.get(id).run();
      }}
    >
      <option value="">{props.heading}</option>
      <For each={props.ids}>
        {(id) => {
          const c = registry.get(id);
          return <option value={id}>{labelOf(c)}{c.keys ? ` (${c.keys[0]})` : ""}</option>;
        }}
      </For>
    </select>
  );
  return { Button, Buttons, Menu };
}
