/** Left panel with tabs, as MuseScore Studio: palettes, instruments (with the mixer) and the assistant. */
import { For, Match, Show, Switch } from "solid-js";
import type { AppContext, Panel } from "../appCommands";
import type { Registry } from "../commands";
import { AssistantPanel } from "./AssistantPanel";
import { Palettes } from "./Palettes";
import { Properties } from "./Properties";
import { SidePanel } from "./SidePanel";

const TABS: [Panel, string][] = [["palettes", "Paletas"], ["properties", "Propiedades"], ["instruments", "Instrumentos"], ["assistant", "Asistente"]];

export function LeftPanel(props: { registry: Registry; ctx: AppContext }) {
  const { ctx } = props;
  return (
    <aside class="side">
      <nav class="tabs" role="tablist">
        <For each={TABS}>
          {([id, label]) => <button role="tab" data-tab={id} aria-selected={ctx.panel() === id} classList={{ on: ctx.panel() === id }} onClick={() => ctx.setPanel(id)}>{label}</button>}
        </For>
      </nav>
      <div class="side-body">
        <Switch>
          <Match when={ctx.panel() === "palettes"}><Palettes registry={props.registry} ctx={ctx} /></Match>
          <Match when={ctx.panel() === "properties"}><Show when={ctx.ed.score()}><Properties ed={ctx.ed} /></Show></Match>
          <Match when={ctx.panel() === "instruments"}><Show when={ctx.ed.score()}><SidePanel ed={ctx.ed} /></Show></Match>
          <Match when={ctx.panel() === "assistant"}><AssistantPanel registry={props.registry} ctx={ctx} /></Match>
        </Switch>
      </div>
    </aside>
  );
}
