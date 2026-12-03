/** Chord symbols and the composition assistant. */
import { createSignal } from "solid-js";
import { api } from "../api";
import type { Editor } from "./editor";

export function createAssistant(ed: Editor) {
  const { score, cursor, setCursor, setStatus, run, apply, setDirty } = ed;

  const toggleChords = async () => {
    const has = !!score()?.chords?.length;
    if (await run(has ? api.clearChords() : api.detectChords())) {
      const n = score()?.chords?.length ?? 0;
      setStatus(has ? "Cifrado de acordes quitado." : n ? `${n} acordes detectados (borrador): revísalos; se dibujan sobre el primer pentagrama.` : "No se detectaron acordes (no hay notas suficientes).");
    }
  };

  const refreshChords = async () => {
    const kept = score()?.chords?.filter((c) => c.manual).length ?? 0;
    if (await run(api.detectChords())) {
      const n = score()?.chords?.length ?? 0;
      setStatus(`Acordes actualizados con las notas actuales: ${n} en total${kept ? `, ${kept} fijados a mano conservados` : ""}.`);
    }
  };

  const accompaniment = async (style: "bass" | "blocks" | "arpeggio") => {
    try {
      const r = await api.addAccompaniment(style);
      apply(r.score, true);
      ed.selectPart(r.part);
      setDirty(true);
      const detected = score()!.chords?.some((c) => !c.manual);
      setStatus(`Acompañamiento «${r.score.parts[r.part].name}» añadido siguiendo el cifrado de acordes${detected ? " (detectado: revísalo con las teclas K o «Actualizar acordes»)" : ""}. Se puede deshacer con Ctrl+Z.`);
    } catch (e) {
      setStatus(String(e));
    }
  };

  /** Continúa la parte del cursor como secuencia (`phrase` compases, `steps` grados) o con una cadencia final (`phrase` = 0). */
  const continuePhrase = async (phrase: number, steps: number, kind: "degrees" | "semitones" | "invert" = "degrees") => {
    const part = cursor().part;
    try {
      const r = await api.continuePhrase(part, phrase, steps, kind);
      apply(r.score, true);
      setCursor({ part, voice: 0, m: r.part, start: 0 });
      setDirty(true);
      const bars = `${phrase} ${phrase > 1 ? "compases" : "compás"}`;
      if (phrase > 0 && kind === "semitones") {
        setStatus(`Modulación añadida (${bars}, ${steps > 0 ? "+" : ""}${steps} semitonos). La armadura cambia donde empieza. Ctrl+Z la quita.`);
        return;
      }
      if (phrase > 0 && kind === "invert") {
        setStatus(`Inversión añadida (${bars}, en espejo por la escala alrededor de la primera nota de la frase). Ctrl+Z la quita.`);
        return;
      }
      setStatus(phrase === 0 ? "Compás final con la tónica añadido. Se puede deshacer con Ctrl+Z." : `Secuencia añadida (${bars}, ${Math.abs(steps)} grado${Math.abs(steps) > 1 ? "s" : ""} ${steps > 0 ? "más arriba" : "más abajo"}). Repite para alargarla; Ctrl+Z la quita.`);
    } catch (e) {
      setStatus(String(e));
    }
  };

  // ---- harmonisation ----------------------------------------------------------
  const [chordsPerBar, setChordsPerBar] = createSignal(1);
  const [sevenths, setSevenths] = createSignal(false);
  const [inversions, setInversions] = createSignal(false);
  const [secondary, setSecondary] = createSignal(false);
  const [harmVariant, setHarmVariant] = createSignal(0);
  const [lastHarm, setLastHarm] = createSignal<{ minor: boolean; progression?: string } | null>(null);

  /** Escribe el cifrado de la parte del cursor (analizando su melodía) o una progresión de números romanos. */
  const harmonize = async (minor: boolean, progression?: string, variant = 0) => {
    const perBar = chordsPerBar();
    try {
      const r = await api.harmonize(cursor().part, minor, progression, perBar, { sevenths: sevenths(), inversions: inversions(), secondary: secondary(), variant });
      setLastHarm({ minor, progression });
      setHarmVariant(variant);
      apply(r.score, true);
      setDirty(true);
      setStatus(`${progression ? `Progresión ${progression}` : `Armonización de la melodía (${minor ? "menor" : "mayor"}${variant > 0 ? `, propuesta ${variant + 1}` : ""})`}: ${r.part} símbolo${r.part > 1 ? "s" : ""} de acorde, ${perBar === 4 ? "hasta uno por pulso (un pulso sin nota nueva se une al anterior)" : perBar === 2 ? "hasta dos por compás (se parte el compás solo donde la música se mueve en su segunda mitad; los compases de 3 tiempos no se parten)" : "uno por compás"}. Pide «Acompañamiento» para tocarlos; Ctrl+Z los quita.`);
    } catch (e) {
      setStatus(String(e));
    }
  };
  const canTryAnother = () => !!lastHarm() && !lastHarm()!.progression;
  const anotherHarmonization = () => {
    const l = lastHarm();
    if (l) return harmonize(l.minor, l.progression, harmVariant() + 1);
  };

  // ---- review -------------------------------------------------------------------
  const [issues, setIssues] = createSignal<Awaited<ReturnType<typeof api.reviewScore>> | null>(null);
  const review = async () => {
    const list = await api.reviewScore();
    if (!list.length) {
      setStatus("Revisión: no se encontró nada raro (tesitura, voces cruzadas, quintas y octavas paralelas o directas, saltos grandes).");
      return;
    }
    setIssues(list);
  };

  return {
    toggleChords, refreshChords, accompaniment, continuePhrase, harmonize, canTryAnother, anotherHarmonization, review, issues, setIssues,
    chordsPerBar, setChordsPerBar, sevenths, setSevenths, inversions, setInversions, secondary, setSecondary,
  };
}

export type Assistant = ReturnType<typeof createAssistant>;
