import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { displayShortcut, labelOf, Registry } from "../commands";
import { Menu, MenuEntry, SEPARATOR } from "../menus";

export function MenuBar(props: { menus: Menu[]; registry: Registry }) {
  const [openMenu, setOpenMenu] = createSignal<string | null>(null);
  const [openSub, setOpenSub] = createSignal<string | null>(null);
  const close = () => {
    setOpenMenu(null);
    setOpenSub(null);
  };
  const show = (label: string) => {
    setOpenSub(null);
    setOpenMenu(label);
  };
  let bar!: HTMLElement;
  // a click elsewhere closes the menu; Escape closes it before the app sees the key
  const outside = (e: MouseEvent) => { if (openMenu() && !bar.contains(e.target as Node)) close(); };
  const escape = (e: KeyboardEvent) => {
    if (openMenu() && e.key === "Escape") {
      e.preventDefault();
      e.stopImmediatePropagation();
      close();
    }
  };
  onMount(() => {
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape, true);
  });
  onCleanup(() => {
    window.removeEventListener("mousedown", outside);
    window.removeEventListener("keydown", escape, true);
  });

  const item = (id: string) => {
    const c = props.registry.get(id);
    return (
      <Show when={c.visible ? c.visible() : true}>
      <button
        class="menu-item"
        data-command={c.id}
        role="menuitem"
        disabled={c.enabled ? !c.enabled() : false}
        onClick={() => { close(); void c.run(); }}
        onMouseEnter={(e) => { if (!e.currentTarget.closest(".submenu")) setOpenSub(null); }}
      >
        <span class="tick">{c.checked?.() ? "✓" : ""}</span>
        <span class="menu-label">{labelOf(c)}</span>
        <span class="shortcut">{props.registry.keysOf(c).length ? displayShortcut(props.registry.keysOf(c)[0]) : ""}</span>
      </button>
      </Show>
    );
  };

  const entry = (e: MenuEntry) => {
    if (e === SEPARATOR) return <div class="menu-sep" />;
    if (typeof e === "string") return item(e);
    return (
      <div class="menu-sub" onMouseEnter={() => setOpenSub(e.label)}>
        <button class="menu-item" role="menuitem" aria-haspopup="true" onClick={() => setOpenSub(openSub() === e.label ? null : e.label)}>
          <span class="tick" />
          <span class="menu-label">{e.label}</span>
          <span class="shortcut">▸</span>
        </button>
        <Show when={openSub() === e.label}>
          <div class="menu-popup submenu" role="menu">
            <For each={e.items}>{(id) => (id === SEPARATOR ? <div class="menu-sep" /> : item(id))}</For>
          </div>
        </Show>
      </div>
    );
  };

  return (
    <nav class="menubar" role="menubar" ref={bar}>
      <For each={props.menus}>
        {(m) => (
          <div class="menu">
            <button class="menu-title" classList={{ open: openMenu() === m.label }} onClick={() => (openMenu() === m.label ? close() : show(m.label))} onMouseEnter={() => { if (openMenu() && openMenu() !== m.label) show(m.label); }}>
              {m.label}
            </button>
            <Show when={openMenu() === m.label}>
              <div class="menu-popup" role="menu">
                <For each={m.items}>{entry}</For>
              </div>
            </Show>
          </div>
        )}
      </For>
    </nav>
  );
}
