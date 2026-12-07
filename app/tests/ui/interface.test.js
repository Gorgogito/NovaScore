// Menus, palettes, toolbar, search, panels and help.
import { uiTest, sleep, NATIVE } from "./driver.js";

uiTest("menús, paletas, barras y paneles", async (app, check) => {
  const { ev, score, key, click, command: cmd, palette } = app;
  const first = async () => (await score()).parts[0].measures[0].events[0];
  const typeIn = async (sel, v) => { await ev(`(() => { const i = document.querySelector(${JSON.stringify(sel)}); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`); await sleep(200); };
  const dialogs = () => ev(`[...document.querySelectorAll(".dialog h2")].map(h => h.textContent).join("|")`);
    await app.start();
    await app.openPalettes(["Claves", "Armaduras", "Indicaciones de compás", "Tempo", "Altura", "Alteraciones", "Dinámicas", "Articulaciones", "Líneas", "Texto", "Grupos irregulares", "Repeticiones y saltos", "Saltos (D.C., D.S.)", "Tablatura"]);
    for (const k of ["n", "c", "d", "e", "f", "g", "Escape", "Home"]) await key(k);
    check("Inicio lleva al principio", await ev(`document.querySelector(".position").textContent === "1.1"`));
    await key("ArrowRight");
    check("posición compás.pulso", await ev(`document.querySelector(".position").textContent === "1.2"`));
    await key("ArrowLeft");

    // every palette applies what it shows
    await palette("mark.dynamic.mf"); check("Dinámicas", (await first()).dynamic === "mf");
    await palette("mark.artic.accent"); check("Articulaciones", (await first()).articulations?.includes("accent"));
    await palette("note.sharp"); check("Alteraciones cambia la nota seleccionada", (await first()).pitches[0].alter === 1, JSON.stringify(await first())); await palette("note.sharp");
    await cmd("note.input"); await palette("note.sharp"); check("en la entrada de notas queda pendiente", await ev(`document.querySelector('.note-bar [data-command="note.sharp"]').classList.contains("on")`)); await palette("note.sharp"); await cmd("note.input");
    await palette("mark.slur"); check("Líneas", (await score()).parts[0].spanners?.some((s) => s.kind === "slur"));
    await palette("mark.line.ottava8va"); check("Altura", (await score()).parts[0].spanners?.some((s) => s.kind === "ottava8va"));
    await palette("key.set.2"); check("Armaduras", (await score()).fifths === 2 && await ev(`document.querySelector('.palettes [data-command="key.set.2"]').classList.contains("on")`));
    await palette("clef.set.bass"); check("Claves", (await score()).parts[0].clef === "bass"); await palette("clef.set.treble");
    await palette("tempo.set.120"); check("Tempo", (await score()).tempo === 120 && await ev(`document.querySelector("input.tempo").value === "120"`));
    await palette("mark.repeatStart"); check("Repeticiones", (await score()).parts[0].measures[0].start_repeat === true);
    await palette("mark.jump.DaCapo").catch(async () => { await click(`.palettes [data-command^="mark.jump."]`); });
    check("Saltos", !!(await score()).parts[0].measures[0].jump);
    await palette("text.staff"); check("Texto abre el editor", await ev(`!!document.querySelector(".text-editor input") && document.activeElement.tagName === "INPUT"`));
    await ev(`document.querySelector(".text-editor input").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`); await sleep(200);
    await palette("note.tuplet.3-2"); check("Grupos irregulares", !!(await first()).tuplet);
    await key("z", { ctrlKey: true });
    // measure 3 is empty: a time signature change there keeps the notes
    for (let i = 0; i < 6; i++) await key("ArrowRight");
    await palette("time.set.3/4"); check("Indicaciones de compás", JSON.stringify((await score()).time_changes ?? []).includes('"num":3'), JSON.stringify((await score()).time_changes));
    await key("Home");

    // toolbar
    await cmd("note.input"); check("lápiz: modo entrada", await ev(`document.querySelector(".status .mode").textContent === "ENTRADA"`)); await cmd("note.input");
    await click(`.note-bar [data-command="note.duration.6"]`); check("duración en la barra", await ev(`document.querySelector('.note-bar [data-command="note.duration.6"]').classList.contains("on")`));
    // outside note entry it also changes the selected note; undo that before going on
    check("y cambia la nota seleccionada", (await first()).ticks === 960, JSON.stringify(await first()));
    await click(`.topbar [data-command="edit.undo"]`);
    await click(`.topbar [data-command="edit.undo"]`); check("deshacer en la barra", ((await score()).time_changes ?? []).length === 0);
    await click(`.topbar [data-command="edit.redo"]`); check("rehacer en la barra", ((await score()).time_changes ?? []).length === 1);
    check("pestaña del documento marca cambios", await ev(`document.querySelector(".doc-tab").textContent.endsWith("•")`));
    await click(`.status [data-command="view.zoomIn"]`); check("zoom abajo a la derecha", await ev(`document.querySelector(".zoom").textContent === "110%"`));
    await key("Tab"); await ev(`document.querySelector('.topbar [data-command="play.toggle"]').click()`); await sleep(1500);
    check("reproducir", await ev(`document.querySelector('.topbar [data-command="play.toggle"]').textContent.includes("Parar")`));
    await cmd("play.rewind"); check("ir al principio detiene y vuelve", await ev(`document.querySelector('.topbar [data-command="play.toggle"]').textContent.includes("Reproducir") && document.querySelector(".position").textContent === "1.1"`));

    // search
    const before = await score();
    await typeIn(".palettes .search", "staccat");
    check("buscar deja solo lo que coincide", await ev(`[...document.querySelectorAll(".palettes .cell")].map(c => c.dataset.command).join() === "mark.artic.staccato,mark.artic.staccatissimo"`), await ev(`[...document.querySelectorAll(".palettes .cell")].map(c => c.dataset.command).join()`));
    await typeIn(".palettes .search", "dinamicas");
    check("sin acentos encuentra la paleta", await ev(`document.querySelectorAll(".palette-group").length === 1`));
    await ev(`document.querySelector(".palettes .search").focus()`); for (const k of ["n", "c"]) await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, bubbles: true, cancelable: true }))`);
    await sleep(300);
    check("escribir en el buscador no toca la partitura", JSON.stringify(await score()) === JSON.stringify(before));
    await typeIn(".palettes .search", "zzz"); check("sin resultados lo dice", await ev(`document.querySelector(".palettes").textContent.includes("Nada coincide")`));
    await typeIn(".palettes .search", "");
    await click(".palette-head", 1); check("una paleta se pliega", await ev(`document.querySelectorAll(".palette-head")[1].getAttribute("aria-expanded") === "false"`));

    // panels
    const tab = () => ev(`document.querySelector(".tabs button.on")?.dataset.tab ?? "oculto"`);
    await key("F7"); check("F7 instrumentos", (await tab()) === "instruments");
    await click(".inst-add button"); check("añadir instrumento desde su pestaña", (await score()).parts.length === 2);
    await key("F8"); check("F8 asistente", (await tab()) === "assistant");
    await click(`.assistant [data-command="chords.toggle"]`); await sleep(500); check("asistente detecta acordes", (await score()).chords?.length > 0);
    await key("F8"); check("F8 otra vez oculta el panel", (await tab()) === "oculto" && await ev(`!document.querySelector(".side")`));
    await key("F9"); check("F9 paletas", (await tab()) === "palettes");
    await cmd("view.instruments"); check("«Mezclador» abre los instrumentos", (await tab()) === "instruments");
    await key("F9");

    // help
    const now = await score();
    await key("F1"); check("F1 abre los atajos", (await dialogs()) === "Atajos de teclado");
    await key("c"); await key("Delete");
    check("con la ayuda abierta las teclas no editan", JSON.stringify(await score()) === JSON.stringify(now));
    await key("Escape"); check("Esc la cierra", (await dialogs()) === "");

    // native dialogs from the File menu
    const menu = async (m, sub, id) => {
      await ev(`[...document.querySelectorAll(".menu-title")].find(b => b.textContent === ${JSON.stringify(m)}).click()`); await sleep(150);
      if (sub) { await ev(`[...document.querySelectorAll(".menu-sub > .menu-item")].find(b => b.querySelector(".menu-label").textContent === ${JSON.stringify(sub)}).click()`); await sleep(150); }
      await click(`.menu-popup [data-command="${id}"]`); await sleep(500);
    };
    const discard = () => ev(`[...document.querySelectorAll(".dialog button")].find(b => b.textContent === "Descartar").click()`);
    if (NATIVE) for (const [sub, id, title, ask] of [["Exportar", "file.export.pdf", "Guardar como"], ["Exportar", "file.export.xml", "Guardar como"], ["Importar", "file.import.mscz", "Abrir", true], [null, "file.save", "Guardar como"]]) {
      await menu("Archivo", sub, id); if (ask) { await discard(); await sleep(400); }
      const r = app.nativeDialog(title, ["-Cancel"]); check(`diálogo de Windows: ${id}`, /cancelado/.test(r), r); await sleep(500);
    }
    if (!NATIVE) await key("z", { ctrlKey: true }), await key("y", { ctrlKey: true });
    await menu("Archivo", null, "file.new"); check("Nuevo pregunta por los cambios", (await dialogs()) === "Cambios sin guardar");
    await ev(`document.querySelector(".dialog button").click()`);
});
