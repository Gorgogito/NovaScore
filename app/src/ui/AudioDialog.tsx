import { createSignal, For, Show } from "solid-js";
import { listen } from "@tauri-apps/api/event";
import { api, AudioOptions } from "../api";
import { TIME_SIGS } from "../constants";

export function AudioDialog(props: { path: string; onCancel: () => void; onImport: (path: string, o: AudioOptions) => void }) {
  const [auto, setAuto] = createSignal(true);
  const [tempo, setTempo] = createSignal(100);
  const [time, setTime] = createSignal("auto");
  const [amp, setAmp] = createSignal(0.5);
  const [voices, setVoices] = createSignal(1);
  const [chords, setChords] = createSignal(false);
  const [engine, setEngine] = createSignal<"general" | "piano">("general");
  const [pianoModel, setPianoModel] = createSignal<string | null>(null);
  api.pianoModelStatus().then(setPianoModel).catch(() => setPianoModel(null));
  const [dl, setDl] = createSignal<{ done: number; total: number } | null>(null);
  const [dlError, setDlError] = createSignal("");
  const downloadModel = async () => {
    setDlError("");
    setDl({ done: 0, total: 98684797 });
    const un = await listen<{ done: number; total: number }>("piano-download", (e) => setDl(e.payload));
    try {
      setPianoModel(await api.downloadPianoModel());
      setEngine("piano");
    } catch (e) {
      // una cancelación del usuario no es un error que mostrar
      if (!String(e).includes("cancelada")) setDlError(String(e));
    } finally {
      un();
      setDl(null);
    }
  };
  const [confirmDel, setConfirmDel] = createSignal(false);
  const deleteModel = async () => {
    try {
      await api.deletePianoModel();
      setPianoModel(null);
      if (engine() === "piano") setEngine("general");
    } catch (e) {
      setDlError(String(e));
    }
    setConfirmDel(false);
  };
  const name = () => props.path.split(/[\\/]/).pop() ?? props.path;
  return (
    <div class="modal" onClick={props.onCancel}>
      <form
        class="dialog"
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => {
          e.preventDefault();
          const [num, den] = time() === "auto" ? [undefined, undefined] : time().split("/").map(Number);
          props.onImport(props.path, { engine: engine(), minRelative: engine() === "piano" ? undefined : amp(), tempo: auto() ? undefined : tempo(), num, den, maxVoices: voices(), chords: chords() });
        }}
      >
        <h2>Importar audio</h2>
        <p title={props.path}>{name()}</p>
        <label>Motor
          <select value={engine()} onChange={(e) => setEngine(e.currentTarget.value as "general" | "piano")}>
            <option value="general">General (cualquier instrumento)</option>
            <option value="piano" disabled={!pianoModel()}>{pianoModel() ? "Piano (alta precisión, usa la GPU)" : "Piano (alta precisión): modelo no instalado"}</option>
          </select>
        </label>
        <Show when={!pianoModel()}>
          <p>
            El motor de piano usa un modelo de 98 MB (licencia CC-BY-4.0, Kong et al.) que se descarga una sola vez y se guarda en tu equipo.{" "}
            <button type="button" disabled={dl() !== null} onClick={downloadModel}>
              {dl() ? `Descargando… ${Math.round((dl()!.done / dl()!.total) * 100)} %` : "Descargar modelo de piano"}
            </button>
            <Show when={dl() !== null}>
              {" "}<button type="button" onClick={() => api.cancelPianoDownload()}>Cancelar descarga</button>
            </Show>
          </p>
          <Show when={dlError()}><p class="error">{dlError()}</p></Show>
        </Show>
        <Show when={pianoModel()}>
          <p>
            Modelo de piano instalado (98 MB).{" "}
            <Show when={!confirmDel()} fallback={
              <>
                ¿Borrarlo? Se puede volver a descargar.{" "}
                <button type="button" onClick={deleteModel}>Sí, borrar</button>{" "}
                <button type="button" onClick={() => setConfirmDel(false)}>No</button>
              </>
            }>
              <button type="button" onClick={() => setConfirmDel(true)}>Borrar modelo de piano</button>
            </Show>
          </p>
          <Show when={dlError()}><p class="error">{dlError()}</p></Show>
        </Show>
        <label>Tempo
          <select value={auto() ? "auto" : "fixed"} onChange={(e) => setAuto(e.currentTarget.value === "auto")}>
            <option value="auto">Automático</option>
            <option value="fixed">Indicar…</option>
          </select>
        </label>
        <Show when={!auto()}>
          <label>{["6/8", "9/8", "12/8"].includes(time()) ? "Pulsos (negra con puntillo) por minuto" : "Negras por minuto"}
            <input type="number" min="20" max="300" value={tempo()} onInput={(e) => setTempo(Number(e.currentTarget.value) || 100)} />
          </label>
        </Show>
        <label>Compás
          <select value={time()} onChange={(e) => setTime(e.currentTarget.value)}>
            <option value="auto">Automático (2/4, 3/4, 4/4 y anacrusa)</option>
            <For each={TIME_SIGS}>{(t) => <option>{t}</option>}</For>
          </select>
        </label>
        <label>Voces por pentagrama
          <select value={voices()} onChange={(e) => setVoices(Number(e.currentTarget.value))}>
            <option value="1">1 (más limpio)</option>
            <option value="2">2 (separa notas largas)</option>
          </select>
        </label>
        <label>
          <input type="checkbox" checked={chords()} onChange={(e) => setChords(e.currentTarget.checked)} /> Detectar también los acordes (cifrado sobre el pentagrama; borrador)
        </label>
        <Show when={engine() === "general"}>
        <label>Sensibilidad: se descartan las notas que suenan menos de {Math.round(amp() * 100)} % de lo que suenan las fuertes
          <input type="range" min="0.4" max="0.9" step="0.05" value={amp()} onInput={(e) => setAmp(Number(e.currentTarget.value))} />
        </label>
        <p>Un porcentaje menor = más notas, pero con más falsas (armónicos). Es un borrador: revísalo.</p>
        </Show>
        <div class="actions">
          <button type="button" onClick={props.onCancel}>Cancelar</button>
          <button type="submit" class="primary">Transcribir</button>
        </div>
      </form>
    </div>
  );
}
