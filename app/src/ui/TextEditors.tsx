/** Floating editors for staff text, lyrics and chord symbols. */
import { Show } from "solid-js";
import type { TextEntry } from "../state/textEntry";

export function TextEditors(props: { text: TextEntry; numberOf: (measure: number) => number }) {
  const text = props.text;
  return (
    <>
      <Show when={text.textEdit()}>
        {(ed) => (
          <div class="text-editor" style={{ position: "fixed", left: "50%", transform: "translateX(-50%)", bottom: "48px", "z-index": 50, background: "var(--panel, #fff)", border: "1px solid var(--ink-dim, #888)", "border-radius": "6px", padding: "8px", display: "flex", gap: "6px", "align-items": "center", "box-shadow": "0 2px 10px rgba(0,0,0,.3)" }}>
            <span>{{ staff: "Texto sobre el pentagrama:", system: "Texto de sistema:", expression: "Texto de expresión:", rehearsal: "Marca de ensayo:" }[ed().kind]}</span>
            <input
              ref={(el) => setTimeout(() => { el.focus(); el.select(); })}
              value={ed().text}
              size={20}
              placeholder={{ staff: "pizz., solo…", system: "Allegro, Tempo I…", expression: "dolce, cantabile…", rehearsal: "A, B, Coda…" }[ed().kind]}
              onKeyDown={(e) => {
                if (e.key === "Enter") { e.preventDefault(); void text.commitText(e.currentTarget.value); }
                else if (e.key === "Escape") { e.preventDefault(); text.setTextEdit(null); }
              }}
            />
            <button onClick={() => void text.commitText("")} title="Borrar">Borrar</button>
            <button onClick={() => text.setTextEdit(null)}>Cancelar</button>
          </div>
        )}
      </Show>

      <Show when={text.lyricEdit()}>
        {(ed) => (
          <div class="lyric-editor" style={{ position: "fixed", left: "50%", transform: "translateX(-50%)", bottom: "48px", "z-index": 50, background: "var(--panel, #fff)", border: "1px solid var(--ink-dim, #888)", "border-radius": "6px", padding: "8px", "box-shadow": "0 2px 10px rgba(0,0,0,.3)", display: "flex", gap: "6px", "align-items": "center" }}>
            <span>Letra, estrofa</span>
            <select value={ed().verse} onChange={(e) => text.startLyrics(Number(e.currentTarget.value))}>
              {[0, 1, 2, 3].map((v) => <option value={v}>{v + 1}</option>)}
            </select>
            <input
              ref={(el) => setTimeout(() => { el.focus(); el.select(); })}
              value={ed().text}
              size={14}
              placeholder="sílaba"
              onInput={(e) => text.setLyricEdit({ ...ed(), text: e.currentTarget.value })}
              onKeyDown={(e) => {
                if (e.key === " " || e.key === "Enter") { e.preventDefault(); void text.lyricCommit(e.currentTarget.value, false); }
                else if (e.key === "-") { e.preventDefault(); void text.lyricCommit(e.currentTarget.value, true); }
                else if (e.key === "_") { e.preventDefault(); void text.lyricUnderscore(e.currentTarget.value); }
                else if (e.key === "Delete" && e.currentTarget.value === "") { e.preventDefault(); void text.lyricClearExtend(); }
                else if (e.key === "Backspace" && e.currentTarget.value === "") { e.preventDefault(); text.lyricBack(); }
                else if (e.key === "Escape") { e.preventDefault(); text.setLyricEdit(null); }
              }}
            />
            <button onClick={() => void text.lyricClearExtend()} title="Quita la línea de melisma de esta nota (también Supr con el campo vacío)">Quitar línea</button>
            <button onClick={() => text.setLyricEdit(null)}>Terminar</button>
          </div>
        )}
      </Show>

      <Show when={text.diagramEdit()}>
        {(ed) => (
          <div class="diagram-editor" style={{ position: "fixed", left: `${Math.max(8, Math.min(ed().x - 20, window.innerWidth - 420))}px`, top: `${Math.max(8, ed().y + 14)}px`, "z-index": 50, background: "var(--panel, #fff)", border: "1px solid var(--ink-dim, #888)", "border-radius": "6px", padding: "8px", "box-shadow": "0 2px 10px rgba(0,0,0,.3)", display: "flex", gap: "6px", "align-items": "center" }}>
            <span>Diagrama, compás {props.numberOf(ed().measure)}:</span>
            <input
              ref={(el) => setTimeout(() => { el.focus(); el.select(); })}
              value={ed().text}
              size={12}
              title="Una cifra por cuerda, de la más grave a la más aguda: x = no se toca, 0 = al aire (x32010). Con trastes de dos cifras, separados por comas. «auto» lo calcula del acorde"
              placeholder="x32010 o auto"
              onKeyDown={(e) => {
                if (e.key === "Enter") { e.preventDefault(); void text.commitDiagram(e.currentTarget.value); }
                else if (e.key === "Escape") { e.preventDefault(); text.setDiagramEdit(null); }
              }}
            />
            <button onClick={() => void text.commitDiagram("auto")} title="Calcula la digitación del símbolo de acorde de este lugar">Automático</button>
            <button onClick={() => void text.commitDiagram("")} title="Quitar este diagrama">Quitar</button>
            <button onClick={() => text.setDiagramEdit(null)}>Cancelar</button>
          </div>
        )}
      </Show>

      <Show when={text.chordEdit()}>
        {(ed) => (
          <div class="chord-editor" style={{ position: "fixed", left: `${Math.max(8, Math.min(ed().x - 20, window.innerWidth - 300))}px`, top: `${Math.max(8, ed().y + 14)}px`, "z-index": 50, background: "var(--panel, #fff)", border: "1px solid var(--ink-dim, #888)", "border-radius": "6px", padding: "8px", "box-shadow": "0 2px 10px rgba(0,0,0,.3)", display: "flex", gap: "6px", "align-items": "center" }}>
            <span>Compás {props.numberOf(ed().measure)}, tiempo {ed().tick / 480 + 1}:</span>
            <input
              ref={(el) => setTimeout(() => { el.focus(); el.select(); })}
              value={ed().text}
              size={9}
              placeholder="Am7, F/A…"
              onKeyDown={(e) => {
                if (e.key === "Enter") { e.preventDefault(); void text.commitChord(e.currentTarget.value); }
                else if (e.key === "Escape") { e.preventDefault(); text.setChordEdit(null); }
              }}
            />
            <button onClick={() => void text.commitChord("")} title="Borrar este acorde">Borrar</button>
            <button onClick={() => text.setChordEdit(null)}>Cancelar</button>
          </div>
        )}
      </Show>
    </>
  );
}
