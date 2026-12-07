# NovaScore — contexto para Claude Code

Editor de partituras libre (GPL-3.0-or-later), alternativa a MuseScore Studio. Tauri 2 + Rust + TypeScript (Solid).
Idioma de trabajo con el usuario: **español**. El detalle completo está en `docs/HANDOFF.md` (léelo primero en una sesión nueva).

## Estado en una línea
Editor funcional y verificado contra MuseScore 4.6: notación completa básica, 4 voces, tuplets, cambios de compás, repeticiones/casillas,
ligaduras de expresión, reguladores, dinámicas, articulaciones, octavas, pedal, trinos, percusión, mezclador, SoundFont, PDF, MIDI,
MusicXML y lectura/escritura de `.mscz`/`.mscx` (v2–v4). **IA local:** audio→partitura, acordes y OMR (Audiveris externo) hechos; asistente simbólico (acompañamiento, armonización de la melodía y progresiones, secuencias con modulación e inversión, cadencia y revisión); cambios de tonalidad a mitad de pieza (`Score.key_changes`) hecho; OMR probado con Audiveris 5.11 real; no hay modelo generativo. Ver `docs/HANDOFF.md` §7.

## Mapa del código (`app/`)
- `crates/nova-core/` — núcleo en Rust, sin UI. `lib.rs` modelo + edición + undo; `io.rs` sonidos/MIDI/MusicXML; `mscx.rs` lector MuseScore; `mscx_write.rs` escritor MuseScore; `excerpts.rs` partes dentro de `.mscz` (copias enlazadas con `eid`/`linkedTo`).
  `measures.rs` duración propia por compás y barras; `tempo.rs` cambios de tempo; `swing.rs` swing (solo mueve lo que suena, en `io::sounds`); `holds.rs` calderones, respiraciones y cesuras; `grace.rs` notas de adorno; `effects.rs` arpegios, trémolos y glissandos; `engraving.rs` plicas y vigas manuales, marcas de ensayo, numeración y tipos de texto; `page.rs` página, márgenes, tamaño del pentagrama y saltos; `adjust.rs` ajustes a mano (posición, forma, visible, color, formato de texto); `style.rs` estilos de texto, encabezado y pie, marcos y archivos `.mss`; `guitar.rs` afinación, cejilla y técnicas de guitarra (`Event.guitar`: bends con forma, vibrato, palm mute, let ring, notas muertas, armónicos; curvas de la rueda de tono en `pitch_bends`) (la cejilla no cambia lo escrito: solo `io::sounds` suma los semitonos; en `.mscx` las cuerdas de `StringData` van como se escriben, `cuerda - transposición`); `gp.rs` importar Guitar Pro 3–5 (convierte a MusicXML; sin verificar con archivos reales); `figured.rs` bajo cifrado (`Event.figures`); `diagrams.rs` diagramas de acordes de guitarra (`Score.diagrams`; búsqueda de digitaciones; `<FretDiagram>` y `<frame>`); `clefs.rs` claves y cambios de clave; `instruments.rs` instrumentos de varios pentagramas (`Part.joined`) y cambios de instrumento (`Part.instrument_changes`; la transposición de un compás es `transpose_at`, no `transpose`); `groups.rs` familias con corchete, orden de instrumentos y partituras de conjunto (catálogo y plantillas en `src/instruments.ts`); `bars.rs` insertar/eliminar compases; `clipboard.rs` copiar/pegar y cambiar duración; `pitches.rs` alteraciones, enarmonía y notas de un acorde; `examples/perf.rs` (tiempos con partituras grandes), `examples/ms_roundtrip.rs`, `examples/mscx_info.rs` y `examples/eval_harmonize.rs` (armonización contra progresiones sintéticas) son herramientas de verificación.
- `crates/nova-audio/` — audio→notas con Basic Pitch (Apache-2.0, ONNX de 225 KB incluido en el binario, `ort`) y `piano.rs`: modelo de piano de alta precisión (ByteDance, pesos CC-BY-4.0, ONNX de 98 MB descargable, GPU por DirectML; ver `docs/MODELOS.md`). Umbrales calibrados: `docs/CALIBRACION.md`. `nova-core/src/quantize.rs` — notas en segundos → `Score` (tonalidad, pentagramas, voces, grupos irregulares 3:2, 5:4 y 6:4); `nova-core/src/assist.rs` — asistente (acompañamiento desde el cifrado y revisión de tesitura/voces/paralelas); `nova-core/src/tab.rs` — tablatura (cuerda/traste, técnicas `Event.tech`; réplica en `src/tab.ts`; entrada por traste con F2); `nova-core/src/chords.rs` — detección de acordes (simbólica, por pulsos; `examples/eval_chords`); `nova-core/src/beats.rs` — seguimiento de pulso (mapa de tempos variable, DP tipo Ellis). Comando Tauri `import_audio` (`src-tauri/src/audio.rs`, hilo aparte) + botón «Importar audio» con diálogo (tempo, compás, sensibilidad). `novascore.exe audio.wav` también lo abre por línea de órdenes.
- `src-tauri/` — comandos Tauri (una función por operación; estado en `Mutex<Document>`), `pdf.rs` (svg2pdf), `images.rs` (PNG y SVG por página, glifos como trazados), `midi_in.rs` (teclado) y `midi_out.rs` (reproducir en un dispositivo; un hilo entrega cada mensaje a su hora), `omr.rs` (partitura impresa → MusicXML con Audiveris como proceso externo, sin empaquetar) y `deskew.rs` (endereza escaneos y fotos torcidos antes del OMR).
- `src/` — interfaz Solid: `App.tsx` (composición y teclado), `appCommands.ts` (todas las órdenes; `commands.ts` es el registro), `selection.ts` (qué está seleccionado; las ediciones en lote, en `nova-core/src/selection.rs`), `menus.ts`, `state/` (estado por tema), `ui/` (barras, menús, panel izquierdo con paletas/instrumentos/asistente, iconos, diálogos; disposición como MuseScore Studio), `ScoreView.tsx` (dibujo SVG con Bravura; en pantalla solo los sistemas visibles, `viewport.ts`), `layout.ts` (maquetación horizontal), `engrave.ts` + `skyline.ts` (evitar colisiones; sus cajas repiten las posiciones de `ScoreView.tsx`: cambiar ambas a la vez), `beams.ts` (vigas), `playback.ts` (SpessaSynth) y `transport.ts` (qué suena y cuándo: pasaje, bucle, pulsos, cuenta previa), `pdfExport.tsx` (las mismas páginas sirven para PDF, PNG, SVG e imprimir), `print.ts`, `audioExport.ts` (WAV con el mismo sintetizador, sin navegador: se prueba en Node).
- `samples/` — MusicXML de ejemplo, uno por funcionalidad. `scripts/` — utilidades (empaquetar, PDF→PNG).

## Comandos
```
cd app && npm install && npm run tauri dev          # ejecutar
cd app/crates/nova-core && cargo test               # 306 tests del núcleo
cd app/crates/nova-audio && cargo test              # 5 tests; audio→notas (Basic Pitch/ONNX). Ejemplos: audio2notes, audio2score, roundtrip (mide F1 sobre samples/)
cd app && npx tsc --noEmit                          # tipos del frontend
cd app && npm test                                  # pruebas del frontend (node --test, tests/)
cd app && npm run test:ui                           # interfaz real (tests/ui; antes recompilar el exe de depuración)
cd app && npx tauri build --debug --no-bundle       # exe de depuración (src-tauri/target/debug/novascore.exe)
NOVASCORE_EXPORT_PDF=salida.pdf novascore.exe archivo.(musicxml|mscz|nova|mid|pdf|png…)   # exporta a PDF sin interacción (sirve para comprobar el dibujo); con salida .png o .svg, a imágenes
```
Verificación contra MuseScore real (necesita MuseScore 4 instalado; variable `MUSESCORE` si no está en `C:\Program Files\MuseScore 4\bin`):
`cd app/crates/nova-core && cargo run --release --example ms_roundtrip -- entrada salida.mscz` → debe imprimir `IDENTICAL NOTES + IDENTICAL SPANNERS + IDENTICAL MARKS`.

## Invariantes y trampas (aprendidas)
- 480 ticks por negra (`PPQ`). `Event.ticks` es la duración **sonora**; dentro de un tuplet la escrita es `notated_ticks()`.
- Las notas guardan la **altura real (sonora)**. Bajo una octava (8va…) se dibujan desplazadas (`displayScore` en TS), y MuseScore guarda la altura *escrita* (el lector/escritor convierten).
- Los spanners (ligaduras, reguladores, octavas, pedal, trinos, casillas) se anclan a **tiempo** `(compás, tick)`, no a notas.
- `sounds()` despliega repeticiones/casillas (`Score::playback_order`); `Sound.start` es tiempo de reproducción.
- Contenido de MuseScore 4 no entendido se conserva literal en `Event.extras`/`Measure.extras`/`Part.ms`/`Score.ms_style` (solo archivos v4).
- Compatibilidad hacia atrás: todos los campos nuevos del modelo llevan `#[serde(default, skip_serializing_if…)]`; un `.nova` antiguo debe abrir.
- Windows: PowerShell 5.1 `Set-Content -Encoding utf8` mete BOM y rompe los JSON de Tauri. En Git Bash, `node -e "…"` con barras invertidas se corrompe: escribe el script a un `.js` y ejecútalo.
- `src-tauri/target` llega a ~11 GB: no copiarlo, no versionarlo.
- Las muestras reales del usuario (Canon, Chopin) estaban en su carpeta Descargas y **no** forman parte del repositorio.

## Cómo trabajar con este usuario
- Avanzar por módulos en el orden acordado; tras cada bloque: tests, comprobación visual (PDF) y, si toca formatos, verificación con MuseScore.
- Informar con honestidad qué se probó y qué no (p. ej. botones de la UI sin probar a mano), límites y pendientes.
- Antes de decisiones que cambian el rumbo (licencias, empaquetado de modelos de IA), preguntar con una recomendación clara.
- Licencia objetivo GPL-3; preferir componentes libres y procesamiento local. Verificar la licencia de **pesos** de modelos, no solo del código.
