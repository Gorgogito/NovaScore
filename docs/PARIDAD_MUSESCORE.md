# Paridad con MuseScore Studio: comparación y plan

Fecha: 2026-12-03. Referencia: MuseScore Studio **4.7.x** ([notas de la 4.7](https://musescore.org/en/4.7), [manual oficial](https://handbook.musescore.org/)).

**Cómo se hizo:** el lado de MuseScore sale del índice del manual y de las notas de la 4.7 (no se probó función por función en el programa). El lado de NovaScore sale de `docs/HANDOFF.md`, del modelo (`nova-core/src/lib.rs`), de los comandos Tauri y de la interfaz (`App.tsx`). No se ejecutó la aplicación para este análisis.

Leyenda: ✅ está · 🟡 parcial · ❌ falta

## Alcance acordado (2026-12-03)

- Plan aprobado, empezando por la fase 0.
- Aplicación de **uso personal**. Instaladores, idiomas y macOS/Linux (fase 7) pierden prioridad.
- Reforzarla al máximo con **IA local y/o APIs libres o de código abierto**. Propuesta: lo local por defecto; cualquier envío a una API externa, opcional y avisado. El detalle de estas mejoras se planifica después de la paridad, salvo que se quiera adelantar algo.

## 0. Problemas encontrados al revisar (resueltos el 2026-12-03, ver HANDOFF)

- **La tecla T no pone la ligadura de prolongación.** En `app/src/App.tsx`, la rama `k === "t"` que abre el texto de pentagrama va antes que la de `toggleTie()`, así que la segunda nunca se alcanza. El botón y la ayuda siguen diciendo «(T)».
- **Se puede perder trabajo:** no hay aviso de cambios sin guardar (cerrar, Nuevo, Abrir, importar) ni autoguardado o recuperación.
- **No hay archivo `LICENSE`** en la raíz, aunque el proyecto es GPL-3.0-or-later.

## 1. Comparación

### Edición básica
| Función | Estado | Detalle |
|---|---|---|
| Entrada por teclado y ratón, acordes, 4 voces | ✅ | |
| Deshacer / rehacer | ✅ | Por instantáneas |
| Selección | 🟡 | Rangos de varias partes y voces, compases, todo, notas sueltas (Ctrl+clic) y marcas para borrarlas; falta «seleccionar similares», el filtro por voz o tipo y marcar un rectángulo con el ratón |
| Copiar / cortar / pegar, repetir selección (R) | ✅ | Portapapeles interno; no copia casillas, claves, armaduras ni tempo |
| Insertar y borrar compases | ✅ | Sin diálogo para insertar varios |
| Duraciones | ✅ | De semifusa a cuadrada, hasta dos puntillos |
| Cambiar la duración de una nota existente | ✅ | De una en una |
| Alteraciones | 🟡 | De 𝄫 a 𝄪 y cambio enarmónico; sin alteraciones de cortesía |
| Quitar una nota de un acorde | ✅ | Clic en la cabeza o Alt+↑↓, y Supr |
| Modos de entrada (inserción, por duración, repitch, tiempo real) | ❌ | |
| Entrada con teclado MIDI | 🟡 | Paso a paso con acordes; sin probar con un dispositivo real; sin entrada en tiempo real |
| Arrastrar notas y elementos con el ratón | 🟡 | Notas en vertical; otros elementos no |
| Editar título, compositor y datos del proyecto | 🟡 | Título, subtítulo, compositor, letrista y derechos; sin el resto de metadatos |
| Buscar / ir a compás, línea de tiempo, navegador | ❌ | |
| Implode / explode, reagrupar ritmos | ❌ | |

### Notación
| Función | Estado | Detalle |
|---|---|---|
| Claves | 🟡 | Sol, fa, do (contralto y tenor) y percusión, con cambios en cualquier punto. Sin otras líneas ni claves octavadas propias |
| Armaduras y cambios, tonalidad por parte | ✅ | Sin armaduras de cortesía |
| Compases y cambios | 🟡 | Lista fija; sin compasillo/alla breve ni compases compuestos o aditivos |
| Anacrusa y compases irregulares | ✅ | Desde «Propiedades del compás»; sin opción al crear la partitura |
| Barras (doble, final, discontinua, punteada) | 🟡 | Sin invisible ni otros tipos |
| Control de vigas y dirección de plicas | 🟡 | Plica arriba/abajo/invertir; empezar, unir o quitar viga; MusicXML y `.mscz`. No: inclinación y altura, vigas entre pentagramas, sobre silencios ni subdivisión; sin efecto en la tablatura |
| Grupos irregulares | 🟡 | 7 proporciones; sin proporción libre ni anidados |
| Ligaduras de prolongación y expresión | ✅ | Sin *laissez vibrer*, sin ajustar su forma |
| Dinámicas y reguladores | ✅ | Lista fija de 12 |
| Articulaciones y ornamentos | 🟡 | 6 + 4 y trino; sin alteraciones en el adorno |
| Calderones, respiraciones, cesuras | ✅ | Calderón normal, corto y largo (se oyen), coma y cesura; MusicXML y `.mscz`. No: calderón sobre la barra de compás, ajuste de la duración |
| Notas de adorno (apoyaturas, mordentes escritos) | ✅ | Acciaccatura y apoyaturas (negra a fusa), grupos, ligadura a la nota; se oyen; MusicXML y `.mscz`. No: adornos posteriores, tablatura, cambiar el valor de uno ya puesto, crear acordes de adorno |
| Trémolos, arpegios, glissandos | ✅ | Arpegio (normal, arriba, abajo), trémolo de 1–3 barras sobre una nota o entre dos, glissando recto u ondulado; se oyen; MusicXML y `.mscz`. No: arpegio entre dos pentagramas, corchetes, texto «gliss.», redoble |
| Cabezas de nota y notas pequeñas | ❌ | Solo la cruz de percusión |
| Repeticiones, casillas, D.C./D.S./coda | ✅ | |
| Compás de repetición (%) | ❌ | |
| Silencios multicompás | 🟡 | En las vistas y los PDF de partes |
| Números de compás, marcas de ensayo | ✅ | Marcas recuadradas con letra automática o texto libre; números en todos, por sistema, cada 5 o 10, u ocultos. Sin ajustar su estilo |
| Octavas y pedal | ✅ | |
| Otras líneas, flechas, corchetes de acorde, ámbito | ❌ | |

### Instrumentos y pentagramas
| Función | Estado | Detalle |
|---|---|---|
| Catálogo de instrumentos | 🟡 | Unos 100, por familias; sin buscador ni variantes de pentagramas; MuseScore tiene cientos |
| Instrumentos transpositores | ✅ | Con vista en altura de concierto |
| Instrumentos de varios pentagramas (piano, órgano) | 🟡 | Piano, órgano y arpa con dos pentagramas, con notación cruzada; sin añadir un tercero |
| Llaves, corchetes, barras entre pentagramas | 🟡 | Llave por instrumento y grupos de familia (corchete, llave o recto, barras unidas). Un solo nivel: sin subcorchetes |
| Reordenar instrumentos | ✅ | Subir y bajar en el panel de instrumentos |
| Cambio de instrumento a mitad de pieza | 🟡 | Desde el principio de un compás; no en percusión ni tablatura, sin cambiar de clave |
| Ocultar pentagramas vacíos, propiedades de pentagrama | 🟡 | Oculta instrumentos enteros que solo tienen silencios; sin ajustes por pentagrama |
| Notación cruzada entre pentagramas | 🟡 | Notas y acordes enteros (no notas sueltas de un acorde); las vigas entre dos pentagramas son horizontales; las alteraciones se calculan en el pentagrama de origen |
| Partes | 🟡 | Pestaña por instrumento, editable y enlazada, con nombre, página, saltos, ajustes y visibilidad propios, PDF e intercambio en `.mscz`; no hay partes con varios instrumentos ni contenido exclusivo de una parte |

### Especializada
| Función | Estado | Detalle |
|---|---|---|
| Tablatura | 🟡 | Afinaciones habituales y propias, y cejilla (se oye; `.mscz` y MusicXML); vibrato, palm mute, let ring, notas muertas y armónicos naturales; tablatura enlazada al pentagrama en `.mscz`. Cejilla solo desde el principio y en todas las cuerdas; sin armónicos artificiales |
| Bendings y dives | 🟡 | Bend, bend y soltar, pre-bend (y soltar), de ½ a 2 tonos, con sonido (rueda de tono); es el `<Bend>` antiguo de MuseScore, no el `GuitarBend` entre notas; sin dives de palanca |
| Diagramas de acordes (trastes) | 🟡 | Dibujo, edición a mano (`x32010`), cálculo automático desde el acorde según la afinación y cejilla, `.mscz` y MusicXML. Sin dedos numerados ni biblioteca de acordes con extensiones |
| Percusión | 🟡 | Juego de 22 instrumentos GM con su línea y cabeza (cruz, cruz con círculo, rombo, triángulo, barra) y paleta «Batería»; `.mscz` lleva el juego completo. Sin juegos personalizables ni voces/plicas por instrumento |
| Cifrado de acordes | ✅ | Sin estilos de tipografía ni reproducción propia |
| Digitaciones | 🟡 | `Event.fingers` (uno por nota, hasta 4 caracteres: 1–5, p i m a); Ctrl+Mayús+F; `<Fingering>` de MuseScore y `<fingering>` de MusicXML. Sin posición ni tipo de letra a mano |
| Bajo cifrado | 🟡 | `Event.figures` (texto: un nivel por palabra, `6 #4`, `7# 5_`); Ctrl+G; `<FiguredBass>` y `<figured-bass>`. Sin paréntesis, texto libre ni líneas de continuación que crucen compases |
| Acordeón, arpa (pedales), mensural, slash | ❌ | |

### Texto
| Función | Estado | Detalle |
|---|---|---|
| Letra con estrofas y melismas | ✅ | 4 estrofas |
| Texto de pentagrama | 🟡 | Solo texto plano |
| Texto de sistema y de expresión | ✅ | Sin formato propio |
| Marcas de tempo y cambios de tempo (rit., accel.) | 🟡 | Cambios a lo largo de la pieza y rit./accel. graduales; sin texto en la indicación de tempo ni «a tempo» |
| Formato (fuente, tamaño, negrita) | 🟡 | Por tipo de texto (estilo) y tamaño, negrita y cursiva por elemento. Sin fuente por elemento, subrayado ni formato de parte de un texto; letra, tempo y dinámicas sin ajuste |
| Encabezado, pie, marcos de texto | 🟡 | Encabezado y pie (izquierda, centro, derecha, macros) y marcos verticales con texto. Sin distinguir páginas pares e impares; MusicXML no los guarda |

### Grabado y página
Es la distancia más grande: la maquetación actual (`layout.ts`) son unas 400 líneas.

| Función | Estado | Detalle |
|---|---|---|
| Dibujo SMuFL (Bravura) | ✅ | |
| Vista de página en el editor y vista continua | 🟡 | Vista de página (hojas una bajo otra) o sistemas seguidos. Sin hojas lado a lado ni vista de una sola línea horizontal |
| Tamaño de página, márgenes, tamaño de pentagrama | ✅ | Papel, orientación, cuatro márgenes y tamaño; MusicXML, `.mscz` y PDF. Sin márgenes distintos en páginas pares |
| Saltos de sistema y de página, espaciado manual | 🟡 | Saltos de sistema y de página. Sin saltos de sección, espaciadores ni ajuste del ancho de los compases |
| Evitar colisiones automáticamente | 🟡 | Marcas, textos, letra, dinámicas, líneas y ligaduras se apartan de las notas y entre sí; pentagramas y sistemas se separan si hace falta. No ajusta el espaciado horizontal ni las partes solo en tablatura |
| Panel de propiedades | 🟡 | Visible, color, posición, extremos y curvatura; plica y viga de las notas. Sin el resto de opciones de MuseScore (tamaño, fuente, autocolocación…) |
| Ajustar a mano la posición y forma de elementos | 🟡 | Arrastrar, flechas y panel: dinámicas, textos, marcas de ensayo, líneas y ligaduras. No tempo, acordes, letra ni articulaciones |
| Estilo de la partitura y archivos de estilo | 🟡 | Textos, encabezado y pie; cargar y guardar `.mss` (página, numeración y textos). No el resto de propiedades de estilo de MuseScore |
| Fuentes musicales alternativas | ❌ | |
| Marcos, imágenes, secciones/movimientos | 🟡 | Solo marcos verticales de texto |

### Sonido
| Función | Estado | Detalle |
|---|---|---|
| Reproducción con SoundFont | ✅ | Con repeticiones, dinámicas, pedal y trinos |
| Mezclador | ✅ | Volumen, mute, solo, panorama, reverb y coro por instrumento. Sin cadena de efectos ni ajustes de la reverb; MuseScore 4 usa su propio mezclador y de estos solo recibe los controladores MIDI |
| Elegir SoundFont propio | ✅ | .sf2, .sf3 y .dls, encima del incluido |
| Metrónomo, cuenta previa, bucle, velocidad de práctica | ✅ | Pulsos según el compás (compuestos a la negra con puntillo), bucle de los compases seleccionados, 25–200 %. Sin elegir el sonido ni el volumen del metrónomo |
| Swing | ✅ | De corcheas o semicorcheas, desde cualquier compás, para toda la partitura. Sin swing por pentagrama ni proporción libre en la interfaz |
| Salida MIDI a un dispositivo | ✅ | Reproducir en un teclado, módulo o puerto virtual. Sin reloj MIDI ni un dispositivo por instrumento |
| VST/VSTi, ASIO | ❌ | Aplazado (decisión de 2026-12-05): exige un motor de audio nativo |
| MuseSounds, sonidos en línea, *sound flags* | ❌ | Ver «Fuera de alcance» |
| Salida/control MIDI | ❌ | |

### Archivos
| Función | Estado | Detalle |
|---|---|---|
| `.mscz/.mscx` leer v2–v4, escribir v4 | ✅ | Lo no entendido se conserva en archivos v4 |
| MusicXML, MIDI | ✅ | |
| PDF | ✅ | |
| PNG, SVG, audio (WAV/MP3/OGG/FLAC), vídeo MP4 | 🟡 | PNG (300 ppp) y SVG por página; audio solo WAV. Sin MP3, OGG, FLAC ni vídeo; sin elegir resolución ni transparencia |
| Importar Guitar Pro | 🟡 | `.gp3`, `.gp4` y `.gp5` (`gp.rs`): pistas con afinación y cejilla, tablatura, ligaduras, repeticiones y casillas, marcas de ensayo, tempo, cifrado y diagramas, hammer-on/pull-off, arrastres, bends, vibrato, silenciado, let ring, notas muertas, armónicos. Sin adornos, trémolos, volúmenes ni cambios de sonido. Guitar Pro 6/7 (`.gpx`, `.gp`) no. **Sin verificar con archivos reales de Guitar Pro** (solo con archivos escritos por la propia prueba) |
| Importar ABC, Capella y otros | ❌ | |
| Abrir cualquier formato desde «Abrir», archivos recientes, varias pestañas | 🟡 | Todos los formatos y recientes; sin pestañas |
| Plantillas y asistente de nueva partitura | 🟡 | 15 plantillas en «Nueva partitura»; sin plantillas propias ni asistente por pasos |
| Imprimir directamente | ✅ | Ctrl+P: la partitura o la parte en pantalla, con la vista previa del sistema |
| «Guardar» sobre el archivo abierto y «Guardar como» | ✅ | Solo `.nova`; los demás formatos se exportan |

### Aplicación
| Función | Estado |
|---|---|
| Barra de menús, paletas personalizables y con búsqueda, espacios de trabajo | 🟡 | Paletas con búsqueda, «Mis favoritos» (clic derecho en un símbolo), mostrar u ocultar y reordenar paletas, y espacios de trabajo Avanzado, Básico, Guitarra y Batería. Sin crear paletas propias con nombre ni guardar espacios propios |
| Atajos configurables, preferencias | 🟡 | Editar ▸ Preferencias (Ctrl+,): se cambia cualquier atajo pulsando las teclas, con aviso si le quita el atajo a otra orden, restablecer uno o todos; se guarda en el equipo. Solo un atajo por orden al editar; sin importar/exportar el mapa de atajos, sin más preferencias (carpetas, autoguardado, reproducción) |
| Temas claro/oscuro, idiomas | 🟡 | Tema oscuro, claro o el del sistema (la hoja de la partitura sigue siendo clara). Solo español |
| Accesibilidad (lector de pantalla, braille) | 🟡 | Región viva que dice el compás, el tiempo, la voz y la nota o acorde del cursor, barra de estado anunciada, foco visible. **Sin probar con un lector de pantalla real.** Tab recorre los paneles y botones (Intro o Espacio los activan; Esc vuelve a la partitura); no se probó el recorrido completo, solo que las teclas no se pierden. Sin braille |
| Plugins | ❌ |
| Línea de órdenes | 🟡 |
| Instaladores y versiones para Windows, macOS, Linux | ❌ (solo probado en Windows, compilando) |

### Lo que NovaScore tiene y MuseScore Studio no trae integrado
Audio a partitura local, detección de acordes, y asistente (acompañamiento, armonización, secuencias, revisión). El reconocimiento de partituras impresas usa Audiveris desde la propia app.

## 2. Plan

**Avance de la fase 0:** puntos 1, 2 y 3 hechos (2026-12-03: registro de órdenes, barra de menús y `App.tsx` repartido en módulos; selección general); del punto 4, completo (duración y barra por compás, tempo, clave e instrumentos de varios pentagramas); el 5, medido y corregido para editar partituras grandes (exportar un PDF grande sigue siendo lento); el 6, pruebas automáticas de la interfaz (`app/tests/ui`). **Fase 0 completa.**

Tamaño relativo: **S** pequeño · **M** medio · **L** grande · **XL** muy grande. No son fechas.

### Fase 0 — Cimientos (M–L)
1. Arreglar la tecla T; aviso de cambios sin guardar; autoguardado y recuperación; `LICENSE`.
2. Partir `App.tsx` (unas 1600 líneas): un registro de comandos del que salgan menús, botones y atajos.
3. Selección general (varias partes y voces, compases completos, elementos).
4. Ampliar el modelo para lo que viene: duración y barra por compás, clave y tempo en el tiempo, instrumento con varios pentagramas. Compatible con `.nova` antiguos.
5. Medir el rendimiento con partituras grandes (hoy cada edición devuelve la partitura entera).
6. Pruebas automáticas de la interfaz.

**Hecho cuando:** nada de lo actual cambia de comportamiento, tests e ida y vuelta con MuseScore siguen idénticos.

### Fase 1 — Edición diaria (L)
Copiar/cortar/pegar y repetir · insertar y borrar compases · todas las duraciones y doble puntillo · dobles alteraciones y enarmonía · quitar notas de un acorde · cambiar duración · título y compositor · arrastrar notas · entrada MIDI · «Abrir» para todos los formatos y recientes · barra de menús.

**Hecho cuando:** se puede copiar una partitura impresa de dos o tres páginas sin salir a MuseScore.

### Fase 2 — Notación que falta (L)
Todas las claves y cambios de clave · anacrusa y compases irregulares · barras · marcas de tempo y cambios graduales · calderones y respiraciones · notas de adorno · trémolos, arpegios, glissandos · vigas y plicas manuales · marcas de ensayo y números de compás · textos de sistema y expresión.

Cada elemento entra completo: modelo, dibujo, interfaz, sonido, MusicXML y `.mscz`.

### Fase 3 — Grabado y página (XL)
Motor de maquetación con evitación de colisiones · vista de página · tamaño, márgenes y escala · saltos y espaciado · panel de propiedades · ajuste manual de elementos · estilo de la partitura · marcos, encabezado y pie · formato de texto.

Es el bloque más caro y el que más se nota en la calidad del resultado.

### Fase 4 — Instrumentos y partes (L)
Instrumentos de varios pentagramas · llaves y corchetes · catálogo amplio y plantillas · reordenar · cambio de instrumento · ocultar pentagramas vacíos · notación cruzada · altura de concierto · partes enlazadas y editables.

### Fase 5 — Sonido y exportación (M–L)
Metrónomo, cuenta previa, bucle, velocidad · swing · panorama y efectos · SoundFont propio · exportar audio, PNG y SVG · imprimir · salida MIDI (hechos). VST3 aplazado (L por sí solo).

### Fase 6 — Escritura especializada (L)
Guitarra completa (capo, afinaciones, bends reales, diagramas) · percusión · digitaciones · bajo cifrado · arpa, acordeón · importar Guitar Pro.

### Fase 7 — Aplicación y distribución (L)
Paletas y espacios de trabajo · preferencias y atajos · temas e idiomas · accesibilidad · plugins · instaladores para Windows, macOS y Linux.

### Opcional o al final
Braille, notación mensural (hecha, abajo), exportar vídeo (hecho, abajo).

**Exportar vídeo (🟡):** Archivo ▸ Exportar ▸ Exportar vídeo: la página se desplaza al sistema que suena, un cursor azul marca la nota (primer pentagrama, voz 1) y va el audio de la pieza con el mismo sintetizador y SoundFont de la reproducción. 1280×720 a 30 fotogramas; MP4 (H.264 + AAC) si el sistema lo graba, si no WebM. Se graba en tiempo real, así que dura lo que la pieza y la ventana no debe minimizarse; Esc cancela. Sin elegir resolución, sin cuenta previa, sin resaltar las notas que suenan, sin mostrar la tablatura aparte ni las partes; el cursor sigue el primer pentagrama. Comprobado en WebView2 de este equipo (MP4): se leyó el vídeo grabado y el fotograma es correcto; no se probó con un reproductor externo.

**Notación mensural (🟡):** Ver ▸ Notación mensural dibuja el instrumento del cursor en mensural blanca: cabezas de rombo (brevis cuadrada, semibrevis y minima huecas, el resto llenas), clave mensural de sol, fa y do, signos de prolación en lugar del compás cuando existen (4/4, 2/2, 3/x, 6/x, 9/x) y sin vigas. Solo cambia el dibujo: la música, el sonido y la reproducción son los mismos. Sin ligaduras mensurales, coloración, proporciones, silencios ni alteraciones mensurales, longa y máxima, ni Mensurstriche; **no viaja a MusicXML ni a MuseScore** (se guarda en `.nova`). Los códigos de los glifos se identificaron mirando la fuente Bravura dibujada, no contra su tabla de nombres.

### Fuera de alcance (propuesta)
- **MuseSounds:** son gratuitos pero no libres; no encajan con GPL y componentes libres.
- **Publicar en MuseScore.com / Audio.com y sonidos en línea:** servicios en la nube, contra el principio de procesamiento local.

## 3. Cierre de cada fase
Tests del núcleo y `tsc` · comprobación visual en PDF · ida y vuelta con MuseScore real si toca formatos · prueba en la aplicación · informe de lo probado y lo no probado.

## 4. Límites de esta comparación
- Agrupa funciones; el manual tiene muchos más detalles (cientos de propiedades de estilo, por ejemplo). Conviene detallar cada fase al empezarla.
- MuseScore anuncia una versión 5.0; no se pudo leer el plan publicado, así que la referencia es 4.7. Conviene fijarla como objetivo para no perseguir un blanco móvil.
