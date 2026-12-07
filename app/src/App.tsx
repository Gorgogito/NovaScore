/** Composition root: creates the state modules, the command registry and the layout. */
import { For, createSignal, onCleanup, onMount, Show } from "solid-js";
import { instruments, partName } from "./types";
import { api } from "./api";
import { measureNumber } from "./types";
import { AppContext, createAppCommands, Help, Panel } from "./appCommands";
import { buildMenus } from "./menus";
import { createCommandControls } from "./ui/CommandControls";
import { ScoreView } from "./ScoreView";
import { createAssistant } from "./state/assistant";
import { createEditor } from "./state/editor";
import { createFiles } from "./state/files";
import { createFret } from "./state/fret";
import { createPlayback } from "./state/playback";
import { createTextEntry } from "./state/textEntry";
import { Dialogs } from "./ui/Dialogs";
import { MenuBar } from "./ui/MenuBar";
import { HelpDialog } from "./ui/HelpDialog";
import { PreferencesDialog } from "./ui/PreferencesDialog";
import { createPrefs } from "./state/prefs";
import { describeCursor } from "./describe";
import type { Registry } from "./commands";
import { MeasureDialog } from "./ui/MeasureDialog";
import { ScoreDialog } from "./ui/ScoreDialog";
import { PageDialog } from "./ui/PageDialog";
import { GuitarDialog } from "./ui/GuitarDialog";
import { StyleDialog } from "./ui/StyleDialog";
import { InstrumentChangeDialog } from "./ui/InstrumentChangeDialog";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Score } from "./types";
import { DEFAULT_SETUP } from "./paginate";
import { createMidi } from "./state/midi";
import { LeftPanel } from "./ui/LeftPanel";
import { TextEditors } from "./ui/TextEditors";
import { Toolbars } from "./ui/Toolbars";
import "./styles.css";

export default function App() {
  const ed = createEditor();
  const files = createFiles(ed);
  const assistant = createAssistant(ed);
  const fret = createFret(ed);
  const text = createTextEntry(ed);
  const playback = createPlayback(ed);
  const [zoom, setZoom] = createSignal(100);
  const [panel, setPanel] = createSignal<Panel | null>("palettes");
  const [help, setHelp] = createSignal<Help | null>(null);
  const [measureDialog, setMeasureDialog] = createSignal(false);
  const [scoreDialog, setScoreDialog] = createSignal(false);
  const [pageDialog, setPageDialog] = createSignal(false);
  const [guitarDialog, setGuitarDialog] = createSignal(false);
  const [styleDialog, setStyleDialog] = createSignal(false);
  const [changeDialog, setChangeDialog] = createSignal(false);
  const scoreData = (s: Score) => ({ title: s.title, composer: s.composer, subtitle: s.subtitle ?? "", lyricist: s.lyricist ?? "", copyright: s.copyright ?? "" });
  /** Something else has the focus: what is played must not end up in the score. */
  const busy = () => !!(measureDialog() || scoreDialog() || pageDialog() || styleDialog() || changeDialog() || guitarDialog() || help() || !ed.score() || files.modalOpen() || assistant.issues() || ["INPUT", "SELECT"].includes(document.activeElement?.tagName ?? ""));
  const midi = createMidi(ed, playback, busy);
  const ctx: AppContext = { midi, ed, files, assistant, fret, text, playback, zoom, setZoom, panel, setPanel, help, setHelp, measureDialog, setMeasureDialog, scoreDialog, setScoreDialog, setChangeDialog, setPageDialog, setStyleDialog, setGuitarDialog };
  const prefs = createPrefs();
  let registryRef: Registry | undefined;
  const registry = createAppCommands(ctx, { track: prefs.track, notify: prefs.notify(() => registryRef) });
  registryRef = registry;
  prefs.loadKeys(registry);
  const menus = buildMenus(registry);
  const { Cell } = createCommandControls(registry);

  // ---- keyboard ----------------------------------------------------------
  /** After Tab the keys drive the control that has the focus (Enter, Space) instead of the score; Esc or a click ends it. */
  let keyboardNav = false;
  const onPointer = () => { keyboardNav = false; };
  const onKey = async (e: KeyboardEvent) => {
    if (measureDialog() || scoreDialog() || pageDialog() || styleDialog() || changeDialog() || guitarDialog()) {
      if (e.key === "Escape") {
        setStyleDialog(false);
        setPageDialog(false);
        setMeasureDialog(false);
        setScoreDialog(false);
        setChangeDialog(false);
        setGuitarDialog(false);
      }
      return;
    }
    if (help()) {
      if (e.key === "Escape") setHelp(null);
      return;
    }
    if (!ed.score() || files.modalOpen() || assistant.issues()) return;
    const tag = (e.target as HTMLElement).tagName;
    if (tag === "INPUT" || tag === "SELECT") return;
    if (e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      keyboardNav = true;
      return;
    }
    if (keyboardNav && !e.ctrlKey && !e.altKey && !e.metaKey) {
      if (e.key === "Escape") {
        keyboardNav = false;
        (document.activeElement as HTMLElement | null)?.blur();
        e.preventDefault();
        return;
      }
      if ((e.target as Element).closest?.("button, [role=menuitem], [role=tab], summary, a")) return;
    }
    if (e.altKey && !e.ctrlKey && !e.metaKey) {
      // Alt is only a shortcut with the arrows; the registry knows which
    } else if (!e.ctrlKey && !e.metaKey) {
      // plain keys never reach the web view (no scrolling, focus changes or reload), bound or not
      e.preventDefault();
      if (e.key.toLowerCase() !== "f2" && (await fret.handleKey(e.key))) return;
    }
    // with a mark picked the arrows move it instead of the notes
    const arrow = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
    const picked = ed.mark();
    if (arrow && picked && picked.type !== "frame" && !e.altKey && !e.shiftKey) {
      e.preventDefault();
      const step = e.ctrlKey || e.metaKey ? 10 : 1;
      await ed.adjustMark(picked, { x: arrow[0] * step, y: arrow[1] * step, relative: true });
      return;
    }
    const command = registry.match(e);
    if (!command) return;
    e.preventDefault();
    await command.run();
  };

  onMount(async () => {
    ed.apply(await api.getScore(), false);
    playback.init();
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onPointer);
    await files.watchClose();
    await files.startup();
    await midi.start();
  });
  onCleanup(() => { window.removeEventListener("keydown", onKey); window.removeEventListener("mousedown", onPointer); });

  return (
    <div class="app">
      <MenuBar menus={menus} registry={registry} />
      <Toolbars registry={registry} ctx={ctx} />

      <div class="workspace">
        <Show when={panel()}>
          <LeftPanel registry={registry} ctx={ctx} />
        </Show>
        <div class="document">
          <Show when={ed.score()}>
            <div class="doc-tabs">
              <button class="doc-tab" classList={{ on: !ed.partMode() }} onClick={() => ed.showPart(null)} title={[files.file() ?? "Todavía sin archivo", ed.dirty() ? "Hay cambios sin guardar" : ""].filter(Boolean).join("\n")}>{ed.score()!.title || "Sin título"}{ed.dirty() ? " •" : ""}</button>
              <Show when={instruments(ed.score()!).length > 1}>
                <For each={instruments(ed.score()!)}>
                  {(r) => <button class="doc-tab part" classList={{ on: !!ed.viewStaves()?.includes(r[0]) }} onClick={() => ed.showPart(r[0])} title="La parte de este instrumento">{partName(ed.score()!, r)}</button>}
                </For>
              </Show>
              <Show when={ed.viewStaves()}>
                <div class="doc-option">
                  <label title="El nombre que llevan la pestaña, el título y el pentagrama de esta parte (vacío: el del instrumento)">
                    Nombre <input type="text" class="part-name" size="14" value={partName(ed.score()!, ed.viewStaves()!)} onChange={(e) => ed.setPartLayout({ name: e.currentTarget.value === ed.score()!.parts[ed.viewStaves()![0]].name ? undefined : e.currentTarget.value })} />
                  </label>
                  <label title="Los compases seguidos de silencio, en un solo bloque (se abren al introducir notas)">
                    <input type="checkbox" class="multi-rests" checked={!ed.score()!.parts[ed.viewStaves()![0]].excerpt?.no_multi_rests} onChange={(e) => ed.setPartLayout({ no_multi_rests: !e.currentTarget.checked })} /> Silencios multicompás
                  </label>
                </div>
              </Show>
            </div>
          </Show>
          <main class="canvas">
            <Show when={ed.score() && ed.layout()} fallback={<p class="loading">Cargando…</p>}>
              <div class="page" classList={{ paged: ed.pageView() }} style={{ width: `${zoom()}%` }}>
                <ScoreView score={ed.shown()!} layout={ed.layout()!} cursor={ed.cursor()} chosen={ed.chosenIndex()} chosenGrace={ed.chosenGrace()} onGrace={ed.chooseGrace} selection={ed.selection()} playing={playback.playing()} inputMode={ed.inputMode()} onPick={ed.onPick} onPickMeasure={ed.selectMeasure} onEditHeader={() => setScoreDialog(true)} onDragPitch={ed.dragPitch} onMark={ed.selectMark} mark={ed.mark()} onMoveMark={(m, x, y) => ed.adjustMark(m, { x, y, relative: true })} onChordClick={(c, x, y) => text.openChordEditor(c.measure, c.tick, x, y)} onDiagramClick={(d, x, y) => text.openDiagramEditor(d.measure, d.tick, x, y)} onTabClick={ed.cycleString} fretLine={fret.fretMode() && fret.tuning() ? { part: ed.cursor().part, string: fret.fretString() } : null} />
              </div>
            </Show>
          </main>
        </div>
      </div>

      <div class="sr-only" aria-live="polite" aria-atomic="true" data-testid="cursor-description">{ed.score() ? describeCursor(ed.score()!, ed.cursor()) : ""}</div>
      <footer class="status">
        <span class="mode" classList={{ on: ed.inputMode() }}>{ed.inputMode() ? "ENTRADA" : "SELECCIÓN"}</span>
        <span>{ed.score() && measureNumber(ed.score()!, ed.cursor().m) === null ? "Anacrusa" : `Compás ${ed.score() ? measureNumber(ed.score()!, ed.cursor().m) : 1}`} · Voz {ed.cursor().voice + 1}</span>
        <span>Duración: {ed.ticks()} ticks</span>
        <span class="grow" role="status" aria-live="polite">{ed.status()}</span>
        <Cell id="view.zoomOut" class="flat" />
        <span class="zoom">{zoom()}%</span>
        <Cell id="view.zoomIn" class="flat" />
      </footer>

      <TextEditors text={text} numberOf={(m) => measureNumber(ed.score()!, m) ?? 0} />
      <Dialogs ed={ed} files={files} assistant={assistant} />
      <Show when={measureDialog() && ed.score()}>
        <MeasureDialog
          score={ed.score()!}
          measure={ed.cursor().m}
          onCancel={() => setMeasureDialog(false)}
          onApply={(ticks) => {
            setMeasureDialog(false);
            void ed.run(api.setMeasureLen(ed.cursor().m, ticks));
          }}
        />
      </Show>
      <Show when={scoreDialog() && ed.score()}>
        <ScoreDialog
          data={scoreData(ed.score()!)}
          onCancel={() => setScoreDialog(false)}
          onApply={(d) => {
            setScoreDialog(false);
            // nothing changed: no undo step and no unsaved mark
            const now = scoreData(ed.score()!);
            if ((Object.keys(now) as (keyof typeof now)[]).some((k) => d[k].trim() !== now[k])) void ed.run(api.setHeader(d.title, d.composer, d.subtitle, d.lyricist, d.copyright));
          }}
        />
      </Show>
      <Show when={changeDialog() && ed.score()}>
        <InstrumentChangeDialog
          part={ed.score()!.parts[ed.cursor().part].name}
          measure={measureNumber(ed.score()!, ed.cursor().m) ?? 0}
          current={ed.score()!.parts[ed.cursor().part].instrument_changes?.find((c) => c.measure === ed.cursor().m)}
          onCancel={() => setChangeDialog(false)}
          onApply={(change) => {
            setChangeDialog(false);
            ed.run(api.setInstrumentChange(ed.cursor().part, ed.cursor().m, change));
          }}
        />
      </Show>
      <Show when={styleDialog() && ed.score()}>
        <StyleDialog
          score={ed.score()!}
          onCancel={() => setStyleDialog(false)}
          onApply={(styles, headerFooter) => {
            setStyleDialog(false);
            void ed.run(api.setStyle(styles, headerFooter));
          }}
          onLoad={async () => {
            setStyleDialog(false);
            const path = await open({ filters: [{ name: "Estilo de MuseScore", extensions: ["mss"] }], multiple: false });
            if (path) await ed.run(api.loadStyle(path));
          }}
          onSave={async () => {
            setStyleDialog(false);
            const path = await save({ filters: [{ name: "Estilo de MuseScore", extensions: ["mss"] }], defaultPath: "estilo.mss" });
            if (path) await api.saveStyle(path).catch((e) => ed.setStatus(String(e)));
          }}
        />
      </Show>
      <Show when={guitarDialog() && ed.score()?.parts[ed.cursor().part]}>
        <GuitarDialog
          part={ed.score()!.parts[ed.cursor().part].name}
          tuning={ed.score()!.parts[ed.cursor().part].tuning}
          capo={ed.score()!.parts[ed.cursor().part].capo ?? 0}
          onCancel={() => setGuitarDialog(false)}
          onApply={(tuning, capo, keepFrets) => {
            const i = ed.cursor().part;
            const p = ed.score()!.parts[i];
            setGuitarDialog(false);
            // nothing changed: no undo step and no unsaved mark
            if ((p.tuning ?? []).join() === (tuning ?? []).join() && (p.capo ?? 0) === capo) return;
            void ed.run(api.setGuitar(i, tuning, capo, keepFrets));
          }}
        />
      </Show>
      <Show when={pageDialog() && ed.score()}>
        <PageDialog
          page={ed.viewed()!.page}
          part={ed.viewStaves() && partName(ed.score()!, ed.viewStaves()!)}
          onCancel={() => setPageDialog(false)}
          onApply={(page) => {
            setPageDialog(false);
            // nothing changed: no undo step and no unsaved mark
            if (JSON.stringify(page) === JSON.stringify(ed.viewed()!.page ?? (page ? DEFAULT_SETUP : null))) return;
            // in a part, its own page; the default there is to follow the score
            if (ed.viewStaves()) void ed.setPartLayout({ page: page ?? undefined });
            else void ed.run(api.setPage(page));
          }}
        />
      </Show>
      <HelpDialog registry={registry} help={help() === "preferences" ? null : help()} onClose={() => setHelp(null)} />
      <PreferencesDialog registry={registry} prefs={prefs} open={help() === "preferences"} onClose={() => setHelp(null)} />
    </div>
  );
}
