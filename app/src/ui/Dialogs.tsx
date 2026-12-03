/** Every modal dialog of the app, in stacking order. */
import { For, Show } from "solid-js";
import { api } from "../api";
import type { Assistant } from "../state/assistant";
import type { Editor } from "../state/editor";
import type { Files } from "../state/files";
import { AudioDialog } from "./AudioDialog";
import { measureNumber } from "../types";
import { NewDialog } from "./NewDialog";

export function Dialogs(props: { ed: Editor; files: Files; assistant: Assistant }) {
  const { ed, files, assistant } = props;
  return (
    <>
      <Show when={files.showNew()}>
        <NewDialog onCancel={() => files.setShowNew(false)} onCreate={files.create} />
      </Show>

      <Show when={assistant.issues()}>
        {(list) => (
          <div class="modal" onClick={() => assistant.setIssues(null)}>
            <div class="dialog" onClick={(e) => e.stopPropagation()}>
              <h2>Revisión de la partitura</h2>
              <p>{list().length} aviso(s). Son sugerencias, no errores seguros: la música puede romper estas reglas a propósito. Pulsa uno para ir al compás.</p>
              <ul class="issues" style={{ "max-height": "50vh", "overflow-y": "auto", "padding-left": "18px", margin: 0 }}>
                <For each={list()}>
                  {(it) => (
                    <li style={{ cursor: "pointer", margin: "4px 0" }} onClick={() => { ed.setCursor({ part: it.part, voice: it.voice, m: it.measure, start: it.tick }); assistant.setIssues(null); ed.setStatus(it.message); }}>
                      <b>Compás {measureNumber(ed.score()!, it.measure) ?? 0}</b>, {ed.score()!.parts[it.part].name}: {it.message}
                    </li>
                  )}
                </For>
              </ul>
              <div class="actions">
                <button type="button" class="primary" onClick={() => assistant.setIssues(null)}>Cerrar</button>
              </div>
            </div>
          </div>
        )}
      </Show>

      <Show when={files.omrSetup()}>
        <div class="modal" onClick={() => files.setOmrSetup(false)}>
          <div class="dialog" onClick={(e) => e.stopPropagation()}>
            <h2>Importar partitura impresa</h2>
            <p>
              NovaScore reconoce partituras escaneadas o en PDF con <b>Audiveris</b>, un programa libre (AGPL-3) que se instala aparte y trabaja en tu equipo, sin enviar nada a internet.
            </p>
            <ol>
              <li>Descarga Audiveris para tu sistema en <b>github.com/Audiveris/audiveris/releases</b> (el instalador de Windows incluye Java; en Linux y macOS hace falta Java 17 o superior).</li>
              <li>Instálalo y vuelve a pulsar «Importar partitura impresa»: se detecta solo en las carpetas habituales.</li>
              <li>Si lo instalaste en otro sitio, elige su ejecutable.</li>
            </ol>
            <p>El resultado es un borrador: revisa las notas, los ritmos y las alteraciones frente a la partitura original.</p>
            <div class="actions">
              <button type="button" onClick={() => files.setOmrSetup(false)}>Cerrar</button>
              <button type="button" class="primary" onClick={files.chooseAudiveris}>Elegir ejecutable de Audiveris…</button>
            </div>
          </div>
        </div>
      </Show>

      <Show when={files.omrBusy()}>
        {(name) => (
          <div class="modal">
            <div class="dialog">
              <h2>Reconociendo partitura…</h2>
              <p title={name()}>{name()}</p>
              <p>Audiveris está leyendo la partitura. Puede tardar varios minutos según el número de páginas.</p>
              <div class="actions">
                <button type="button" onClick={() => api.cancelOmr()}>Cancelar</button>
              </div>
            </div>
          </div>
        )}
      </Show>

      <Show when={files.audioFile()}>
        {(path) => <AudioDialog path={path()} onCancel={() => files.setAudioFile(null)} onImport={files.importAudio} />}
      </Show>

      <Show when={files.recovery()}>
        {(r) => (
          <div class="modal top">
            <div class="dialog" role="alertdialog">
              <h2>Recuperar trabajo sin guardar</h2>
              <p>
                NovaScore se cerró sin guardar «{r().title}». La copia es de hace {r().age_secs < 3600 ? `${Math.max(1, Math.round(r().age_secs / 60))} min` : r().age_secs < 86400 ? `${Math.round(r().age_secs / 3600)} h` : `${Math.round(r().age_secs / 86400)} días`}.
              </p>
              <div class="actions">
                <button type="button" onClick={files.dropRecovery}>Descartar copia</button>
                <button type="button" class="primary" ref={(el) => setTimeout(() => el.focus())} onClick={files.recover}>Recuperar</button>
              </div>
            </div>
          </div>
        )}
      </Show>

      <Show when={files.unsaved()}>
        <div class="modal top" onKeyDown={(e) => { if (e.key === "Escape") void files.resolveUnsaved("cancel"); }}>
          <div class="dialog" role="alertdialog">
            <h2>Cambios sin guardar</h2>
            <p>«{ed.score()!.title}» tiene cambios que se perderán si no los guardas.</p>
            <div class="actions">
              <button type="button" onClick={() => void files.resolveUnsaved("cancel")}>Cancelar</button>
              <button type="button" onClick={() => void files.resolveUnsaved("discard")}>Descartar</button>
              <button type="button" class="primary" ref={(el) => setTimeout(() => el.focus())} onClick={() => void files.resolveUnsaved("save")}>Guardar</button>
            </div>
          </div>
        </div>
      </Show>
    </>
  );
}
