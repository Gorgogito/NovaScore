import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, Match, Switch, untrack } from "solid-js";
import { DRUM_X, drumHeadGlyph } from "./drum";
import { ACC_GLYPH, ARTIC_GLYPH, CLEFS, mensuralHead, MENSURAL_CLEF, mensuralTime, dynamicText, ORNAMENT_GLYPH, BREATH_GLYPH, FERMATA_GLYPH } from "./glyphs";
import { GRACE_SCALE, JOINED_GAP, baseOf, cancelledSigns, LayoutResult, LEvent, LLane, LMeasure, LSystem, LYRIC_CHAR_W, LYRIC_LINE, FIG_LINE, SP, TAB_LYRIC_DY, TAB_SP, tabHeight, staffIdx, STAFF_H } from "./layout";
import { harmonicNode, tabPositions } from "./tab";
import { partLabel, showsNumber, tremoloPair, families, instruments, transposeAt, ClefKind, changeAt, clefAt, chordName, ChordMark, Cursor, FretDiagram, EventData, JUMP_TEXT, keyAt, lyricCovers, measureLen, measureNumber, notatedTicks, partKeyAt, Pitch, PPQ, pitchMidi, Score, Spanner, SpPos, voiceEvents } from "./types";
import { findEvent, Mark, Selection } from "./selection";
import { followScroll, systemsInBand } from "./viewport";
import { adjustOf, look, sameMark } from "./adjust";
import { expand, fontOf, textAttrs } from "./textStyle";
import { headY, keys, printedTempos, rehearsalWidth, slurHeight, systemTexts, tempoX, tickX } from "./engrave";
import { BEAM_T, HEAD_W, computeBeams, crossLane, flagsOf, type BeamGeo } from "./beams";

const g = (cp: number) => String.fromCodePoint(cp);
const g2 = g;
const FONT = String(SP * 4);
const REST_GLYPH: Record<number, number> = { 3840: 0xe4e2, 1920: 0xe4e3, 960: 0xe4e4, 480: 0xe4e5, 240: 0xe4e6, 120: 0xe4e7, 60: 0xe4e8, 30: 0xe4e9 };
const FLAG_UP = [0, 0xe240, 0xe242, 0xe244, 0xe246];
const FLAG_DOWN = [0, 0xe241, 0xe243, 0xe245, 0xe247];

interface Props {
  score: Score;
  layout: LayoutResult;
  cursor: Cursor;
  /** Index, within the chord under the cursor, of the one note chosen. */
  chosen?: number | null;
  /** Index of the grace note chosen on the event under the cursor, and a click on one. */
  chosenGrace?: number | null;
  onGrace?: (index: number) => void;
  playing: string | null;
  inputMode: boolean;
  /** `extend` is true when Shift was held (extend the selection), `toggle` with Ctrl (add or remove one event). */
  onPick: (part: number, voice: number, m: number, start: number, pos: number | null, extend: boolean, toggle: boolean) => void;
  selection?: Selection | null;
  /** Double click on a measure (outside note entry). */
  onPickMeasure?: (part: number, m: number) => void;
  /** A note head dragged up or down by `steps` lines and spaces; `index` is the note within its chord. */
  onDragPitch?: (part: number, voice: number, m: number, start: number, index: number, steps: number) => void;
  /** Double click on the title or the composer. */
  onEditHeader?: () => void;
  /** Click on a slur, line, dynamic or staff text, and the one that is selected. */
  onMark?: (mark: Mark) => void;
  /** A mark was dragged: how far, in tenths of a staff space. */
  onMoveMark?: (m: Mark, dx: number, dy: number) => void;
  mark?: Mark | null;
  /** Click on a chord symbol (screen position for the editor). */
  onChordClick?: (c: ChordMark, x: number, y: number) => void;
  onDiagramClick?: (d: FretDiagram, x: number, y: number) => void;
  /** Click on a fret number of a tablature staff: the app moves that note to another string. */
  onTabClick?: (part: number, voice: number, measure: number, start: number, midi: number) => void;
  /** String line to highlight while entering notes by fret. */
  fretLine?: { part: number; string: number } | null;
  /** Static rendering for export: fixed size, no hit areas. */
  printMode?: boolean;
  /** Draw the title and composer (first page only when printing). */
  showTitle?: boolean;
  footer?: string;
  /** Number (from 1) of the page being exported and how many there are, for the header and footer of the score. */
  pageNumber?: [number, number];
}

export function ScoreView(props: Props) {
  /** How far a mark was moved to be clear of the rest. */
  const shift = (key: string) => props.layout.shifts?.get(key) ?? 0;
  // ---- only what is on screen is drawn -------------------------------------
  let svg!: SVGSVGElement;
  /** First and last system near the screen; printing draws them all. */
  const [band, setBand] = createSignal<[number, number]>([0, -1], { equals: (a, b) => a[0] === b[0] && a[1] === b[1] });
  const drawn = (i: number) => props.printMode || (i >= band()[0] && i <= band()[1]);
  const measureBand = () => {
    const canvas = svg.closest(".canvas");
    const box = svg.getBoundingClientRect();
    if (!canvas || !box.width) return setBand([0, props.layout.systems.length - 1]);
    const view = canvas.getBoundingClientRect();
    const scale = box.width / props.layout.width;
    // half a screen more on each side, so that scrolling does not show blank paper
    const margin = view.height / 2;
    setBand(systemsInBand(props.layout.systems.map((s) => s.top), props.layout.height, (view.top - margin - box.top) / scale, (view.bottom + margin - box.top) / scale));
  };
  // while playing, the page follows the music: it moves when the music reaches a system that is not all on screen
  let followed = -1;
  createEffect(
    on(
      () => props.playing,
      (playing) => {
        if (!playing) {
          followed = -1;
          return;
        }
        const measure = Number(playing.split(":")[0]);
        const i = props.layout.systems.findIndex((s) => s.measures.some((m) => m.index <= measure && measure < m.index + (m.restSpan ?? 1)));
        const canvas = svg.closest(".canvas");
        // only on reaching another system, so that scrolling by hand is not fought on every note
        if (i < 0 || i === followed || !canvas) return;
        followed = i;
        const box = svg.getBoundingClientRect();
        const view = canvas.getBoundingClientRect();
        const scale = box.width / props.layout.width;
        const sys = props.layout.systems[i];
        const end = props.layout.systems[i + 1]?.top ?? props.layout.height;
        const dy = followScroll(box.top + (sys.top - 40) * scale - view.top, box.top + (end - 40) * scale - view.top, view.height);
        if (dy) canvas.scrollBy({ top: dy, behavior: "smooth" });
      },
    ),
  );

  onMount(() => {
    if (props.printMode) return;
    const canvas = svg.closest(".canvas");
    canvas?.addEventListener("scroll", measureBand, { passive: true });
    // zoom, window size and the side panel all change the size of one of these
    const sizes = new ResizeObserver(measureBand);
    sizes.observe(svg);
    if (canvas) sizes.observe(canvas);
    createEffect(() => measureBand());
    onCleanup(() => {
      canvas?.removeEventListener("scroll", measureBand);
      sizes.disconnect();
    });
  });

  const timeDigits = (n: number) => [...String(n)].map((d) => g(0xe080 + Number(d))).join("");

  /** Click area above and below a staff: the staves of one instrument are closer and share the gap. */
  const reachUp = (part: number) => (props.score.parts[part].joined ? JOINED_GAP / 2 : 34);
  const reachDown = (part: number) => (props.score.parts[part + 1]?.joined ? JOINED_GAP / 2 : 34);

  // ---- dragging a note head ------------------------------------------------
  const [drag, setDrag] = createSignal<{ at: string; index: number; steps: number } | null>(null);
  let stopDrag: (() => void) | null = null;
  onCleanup(() => stopDrag?.());
  /** Start dragging the head at staff position `pos`, if there is one there. */
  const beginDrag = (e: MouseEvent, lane: LLane, le: LEvent, m: LMeasure, pos: number, startY: number) => {
    const ev = le.ev;
    if (!props.onDragPitch || ev.kind !== "note" || props.score.parts[lane.part].percussion) return;
    const far = ev.pitches.map((p) => Math.abs(staffIdx(false, p) - le.bottom - pos));
    const near = Math.min(...far);
    if (near > 1) return;
    const index = far.indexOf(near);
    const at = `${lane.part}:${lane.voice}:${m.index}:${ev.start}`;
    const toLocal = (y: number) => {
      const p = svg.createSVGPoint();
      p.y = y;
      return p.matrixTransform(svg.getScreenCTM()!.inverse()).y;
    };
    e.preventDefault(); // no text selection while dragging
    const move = (ev2: MouseEvent) => {
      if (!(ev2.buttons & 1)) return stop(); // the button was released where we could not see it
      const steps = Math.round((startY - toLocal(ev2.clientY)) / (SP / 2));
      setDrag(steps ? { at, index, steps } : null);
    };
    const up = () => {
      const d = drag();
      stop();
      if (d) props.onDragPitch!(lane.part, lane.voice, m.index, ev.start, d.index, d.steps);
    };
    const cancel = (k: KeyboardEvent) => {
      if (k.key !== "Escape") return;
      k.stopImmediatePropagation();
      stop();
    };
    const stop = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      window.removeEventListener("keydown", cancel, true);
      setDrag(null);
      stopDrag = null;
    };
    stopDrag?.();
    stopDrag = stop;
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    window.addEventListener("keydown", cancel, true);
  };

  const renderHit = (lane: LLane, le: LEvent, top: number, m: LMeasure) => (
    <rect
      x={le.slotX - 2}
      y={top - reachUp(lane.part)}
      width={Math.max(le.slotW, 8)}
      height={STAFF_H + reachUp(lane.part) + reachDown(lane.part)}
      fill="transparent"
      style={{ cursor: "pointer" }}
      onMouseDown={(e) => {
        if (e.detail === 2 && !props.inputMode && !e.shiftKey && !e.ctrlKey && !e.metaKey && props.onPickMeasure) {
          e.preventDefault();
          props.onPickMeasure(lane.part, m.index);
          return;
        }
        const svg = (e.currentTarget as SVGRectElement).ownerSVGElement!;
        const pt = svg.createSVGPoint();
        pt.x = e.clientX;
        pt.y = e.clientY;
        const p = pt.matrixTransform(svg.getScreenCTM()!.inverse());
        const tabOnly = !!props.score.parts[lane.part].tab_only;
        const pos = Math.round((top + STAFF_H - p.y) / (SP / 2));
        props.onPick(lane.part, lane.voice, m.index, le.ev.start, tabOnly || le.cross ? null : pos, e.shiftKey, e.ctrlKey || e.metaKey);
        const grace = le.graces.findIndex((x) => p.x >= le.x + x.dx - 2 && p.x <= le.x + x.dx + HEAD_W * GRACE_SCALE + 2);
        if (grace >= 0 && !props.inputMode && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
          props.onGrace?.(grace);
          return;
        }
        if (e.button === 0 && !tabOnly && !props.inputMode && !e.shiftKey && !e.ctrlKey && !e.metaKey) beginDrag(e, lane, le, m, pos, p.y);
      }}
    />
  );

  /** Fermata over (or under, in the lower voices) a note or rest, and the breath mark after it.
   *  `high` and `low` are the highest and lowest points already taken by the event. */
  const holdMarks = (lane: LLane, le: LEvent, x: number, top: number, high: number, low: number, color: string) => {
    const { fermata, breath } = le.ev;
    const below = lane.voice % 2 === 1;
    return (
      <>
        <Show when={fermata}>
          <text class="fermata" x={x} y={below ? Math.max(low, top + STAFF_H) + 14 : Math.min(high, top) - 7} text-anchor="middle" font-family="Bravura" font-size={FONT} fill={color}>
            {g(FERMATA_GLYPH[fermata!][below ? 1 : 0])}
          </text>
        </Show>
        <Show when={breath}>
          <text class="breath" x={le.slotX + le.slotW - (breath === "caesura" ? 8 : 4)} y={breath === "caesura" ? top + SP : top - 5} text-anchor="middle" font-family="Bravura" font-size={FONT} fill={color}>
            {g(BREATH_GLYPH[breath!])}
          </text>
        </Show>
      </>
    );
  };

  /** The small notes before a note: stems up, beamed together, with their slur to it. */
  const graceNotes = (lane: LLane, le: LEvent, m: LMeasure, top: number, mainLow: number, color: () => string) => {
    const graces = le.ev.grace ?? [];
    if (!le.graces.length) return null;
    const percussion = props.score.parts[lane.part].percussion;
    const k = GRACE_SCALE;
    const size = String(SP * 4 * k);
    const w = HEAD_W * k;
    const bottomY = top + STAFF_H + (le.dy ?? 0);
    const notes = le.graces.map((g, i) => {
      const x = le.x + g.dx;
      const heads = graces[i].pitches.map((p) => ({ pos: staffIdx(percussion, p) - le.bottom, y: bottomY - (staffIdx(percussion, p) - le.bottom) * (SP / 2), x: percussion && DRUM_X.has(pitchMidi(p)) }));
      const ys = heads.map((h) => h.y);
      return { i, x, g, grace: graces[i], heads, high: Math.min(...ys), low: Math.max(...ys), stem: x + w - 0.4 };
    });
    const flags = Math.min(...notes.map((n) => flagsOf(n.grace.ticks)));
    const beamed = notes.length > 1 && flags > 0;
    const beamY = Math.min(...notes.map((n) => n.high)) - 2.6 * SP;
    const tip = (n: (typeof notes)[number]) => (beamed ? beamY : n.high - 2.4 * SP);
    const tint = (i: number) => {
      const here = props.cursor.part === lane.part && props.cursor.voice === lane.voice && props.cursor.m === m.index && props.cursor.start === le.ev.start;
      if (props.chosenGrace === null || props.chosenGrace === undefined) return color();
      return here && props.chosenGrace === i ? "var(--accent)" : "var(--ink)";
    };
    const slurred = notes.find((n) => n.grace.slur);
    return (
      <g class="graces">
        <For each={notes}>
          {(n) => (
            <g class="grace">
              <For each={n.heads}>
                {(h) => (
                  <>
                    <For each={[...Array(Math.max(0, Math.floor(-h.pos / 2))).keys()].map((j) => bottomY + (j + 1) * SP).concat([...Array(Math.max(0, Math.floor((h.pos - 8) / 2))).keys()].map((j) => top - (j + 1) * SP))}>
                      {(ly) => <line x1={n.x - 2} x2={n.x + w + 2} y1={ly} y2={ly} stroke="var(--ink)" stroke-width={1} />}
                    </For>
                    <text x={n.x} y={h.y} font-family="Bravura" font-size={size} fill={tint(n.i)}>{g(h.x ? 0xe0a9 : n.grace.ticks >= 960 ? 0xe0a3 : 0xe0a4)}</text>
                  </>
                )}
              </For>
              <For each={n.g.accs}>
                {(a) => <text x={n.x - 8} y={n.heads[a.pitchIndex].y} font-family="Bravura" font-size={size} fill={tint(n.i)}>{g(ACC_GLYPH[a.alter])}</text>}
              </For>
              <line x1={n.stem} x2={n.stem} y1={n.low} y2={tip(n)} stroke={tint(n.i)} stroke-width={0.9} />
              <Show when={!beamed && flagsOf(n.grace.ticks) > 0}>
                <text x={n.stem - 0.4} y={tip(n)} font-family="Bravura" font-size={size} fill={tint(n.i)}>{g(FLAG_UP[flagsOf(n.grace.ticks)])}</text>
              </Show>
              <Show when={n.grace.slash && n.i === 0}>
                <line class="grace-slash" x1={n.stem - 4} y1={tip(n) + 11} x2={n.stem + 6} y2={tip(n) + 3} stroke={tint(n.i)} stroke-width={1} />
              </Show>
            </g>
          )}
        </For>
        <Show when={beamed}>
          <For each={[...Array(flags).keys()]}>
            {(j) => <line x1={notes[0].stem - 0.4} x2={notes[notes.length - 1].stem + 0.4} y1={beamY + 1.4 + j * 4.2} y2={beamY + 1.4 + j * 4.2} stroke="var(--ink)" stroke-width={2.8} />}
          </For>
        </Show>
        <Show when={slurred}>
          {(n) => {
            const x1 = n().x + w / 2;
            const x2 = le.x + 5;
            const y1 = n().low + 4;
            const y2 = mainLow + 6;
            return <path class="grace-slur" d={`M ${x1} ${y1} Q ${(x1 + x2) / 2} ${Math.max(y1, y2) + 7} ${x2} ${y2}`} fill="none" stroke="var(--ink)" stroke-width={1.1} stroke-linecap="round" />;
          }}
        </Show>
      </g>
    );
  };

  /** The wavy line before a rolled chord, with an arrow head when it says which way. */
  const arpeggioLine = (x: number, from: number, to: number, kind: string, color: string) => {
    const steps = Math.max(2, Math.round((to - from) / 5));
    const h = (to - from) / steps;
    const d = `M ${x} ${from}` + Array.from({ length: steps }, (_, i) => ` q ${i % 2 ? -4 : 4} ${h / 2} 0 ${h}`).join("");
    const head = kind === "up" ? `M ${x - 3.5} ${from + 1} L ${x} ${from - 5} L ${x + 3.5} ${from + 1} Z` : kind === "down" ? `M ${x - 3.5} ${to - 1} L ${x} ${to + 5} L ${x + 3.5} ${to - 1} Z` : "";
    return (
      <g class="arpeggio">
        <path d={d} fill="none" stroke={color} stroke-width={1.4} stroke-linecap="round" />
        <Show when={head}><path d={head} fill={color} /></Show>
      </g>
    );
  };

  /** The line from a note to the next one it slides to. */
  const glissLine = (x1: number, y1: number, x2: number, y2: number, wavy: boolean, color: string) => {
    const len = Math.hypot(x2 - x1, y2 - y1);
    const angle = (Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI;
    const waves = Math.max(1, Math.floor(len / 8));
    const w = len / waves;
    const d = wavy ? `M 0 0` + ` q ${w / 4} -3.5 ${w / 2} 0 t ${w / 2} 0`.repeat(waves) : `M 0 0 L ${len} 0`;
    return <path class="gliss" d={d} transform={`translate(${x1} ${y1}) rotate(${angle})`} fill="none" stroke={color} stroke-width={1.3} stroke-linecap="round" />;
  };

  const renderEvent = (lane: LLane, le: LEvent, k: number, top: number, m: LMeasure, sys: LSystem, geo: BeamGeo) => {
    const partIdx = lane.part;
    const ev = le.ev;
    const part = props.score.parts[partIdx];
    // the bottom line of the staff it is written on
    const bottomY = top + STAFF_H + (le.dy ?? 0);
    const bottomIdx = le.bottom;
    // each note of a two-note tremolo is written with twice its length
    const { base, dots } = baseOf(le.pair ? 2 * ev.ticks : notatedTicks(ev));
    const inSelection = () => !!props.selection?.keys.has(`${partIdx}:${lane.voice}:${m.index}:${ev.start}`);
    const selected = () => inSelection() || (props.cursor.part === partIdx && props.cursor.voice === lane.voice && props.cursor.m === m.index && props.cursor.start === ev.start);
    const isPlaying = () => props.playing === `${m.index}:${ev.start}`;
    /** Colour of the note or rest when nothing highlights it (changed by hand, or hidden). */
    const ownInk = () => look(adjustOf(ev, "note"), !!props.printMode).ink;
    const color = () => (isPlaying() ? "var(--play)" : selected() ? "var(--accent)" : ownInk());
    /** With one note of the chord chosen, only its head keeps the accent. */
    const headColor = (i: number) => {
      const here0 = props.cursor.part === partIdx && props.cursor.voice === lane.voice && props.cursor.m === m.index && props.cursor.start === ev.start;
      // with a grace note chosen the note itself is not what the keys act on
      if (here0 && props.chosenGrace !== null && props.chosenGrace !== undefined && !isPlaying()) return ownInk();
      const one = props.chosen;
      if (one === null || one === undefined || isPlaying()) return color();
      const here = props.cursor.part === partIdx && props.cursor.voice === lane.voice && props.cursor.m === m.index && props.cursor.start === ev.start;
      return here && i !== one ? ownInk() : color();
    };
    // The highlight also carries the staff text above the staff, so notes and rests share it.
    const hl = (
      <>
        <Show when={props.cursor.part === partIdx && props.cursor.voice === lane.voice && props.cursor.m === m.index && props.cursor.start === ev.start}>
          {/* which way the stem of the note at the cursor is drawn, for "flip stem" */}
          <g data-cursor-stem={le.stemUp ? "up" : "down"} />
        </Show>
        <Show when={selected() || isPlaying()}>
          <rect x={le.slotX - 2} y={top - 12} width={Math.max(le.slotW, 8)} height={STAFF_H + 24} rx={4}
            fill={isPlaying() ? "var(--play)" : "var(--accent)"} opacity={0.14} pointer-events="none" />
        </Show>
        <Show when={ev.text}>
          <text class="staff-text" x={le.x - 2 + (adjustOf(ev, "text").x ?? 0)} y={top - 14 + (adjustOf(ev, "text").y ?? 0) + shift(keys.event("text", partIdx, lane.voice, m.index, ev.start))} fill={look(adjustOf(ev, "text"), !!props.printMode).ink} {...textAttrs(props.score, "staff", adjustOf(ev, "text"))}>{ev.text}</text>
        </Show>
        <Show when={ev.expression}>
          <text class="expression" x={le.x - 2 + (adjustOf(ev, "expression").x ?? 0) + (ev.dynamic ? 12 + ev.dynamic.length * 10 : 0)} y={top + STAFF_H + 34 + (adjustOf(ev, "expression").y ?? 0) + shift(keys.event("expr", partIdx, lane.voice, m.index, ev.start))} fill={look(adjustOf(ev, "expression"), !!props.printMode).ink} {...textAttrs(props.score, "expression", adjustOf(ev, "expression"))}>{ev.expression}</text>
        </Show>
      </>
    );

    if (ev.kind === "rest") {
      const fullMeasure = ev.start === 0 && ev.ticks === measureLen(props.score, m.index);
      const glyphBase = fullMeasure ? 1920 : base;
      const cx = fullMeasure ? m.x + m.headerW + (m.width - m.headerW) / 2 - 6 : le.x;
      // With several voices, odd voices move their rests down and even ones up.
      const voiceShift = lane.multi ? (lane.voice % 2 === 0 ? -2 * SP : 2 * SP) : 0;
      // the whole rest hangs from the fourth line; the breve rest fills the space under it
      const y = (glyphBase === 1920 ? top + SP : top + 2 * SP) + voiceShift;
      return (
        <g>
          {hl}
          <text x={cx} y={y} font-family="Bravura" font-size={FONT} fill={color()}>{g(REST_GLYPH[glyphBase] ?? REST_GLYPH[480])}</text>
          <For each={fullMeasure ? [] : [...Array(dots).keys()]}>
            {(i) => <text x={cx + 14 + i * 5} y={top + 1.5 * SP + voiceShift} font-family="Bravura" font-size={FONT} fill={color()}>{g(0xe1e7)}</text>}
          </For>
          {holdMarks(lane, le, cx + 6, top, y - SP, y + SP, color())}
        </g>
      );
    }

    // ---- note / chord -------------------------------------------------
    const up = le.stemUp;
    const headW = part.mensural ? HEAD_W : base >= 3840 ? 24 : base >= 1920 ? 16.8 : HEAD_W;
    const head = part.mensural ? mensuralHead(base) : base >= 3840 ? 0xe0a0 : base >= 1920 ? 0xe0a2 : base >= 960 ? 0xe0a3 : 0xe0a4;
    // a stopped string has a cross for a head, a natural harmonic a diamond
    const fretted = !!part.tuning && !part.percussion;
    const guitarHead = !fretted ? null : ev.guitar?.dead ? [0xe0a7, 0xe0a8, 0xe0a9, 0xe0a9] : ev.guitar?.harmonic ? [0xe0d8, 0xe0d9, 0xe0db, 0xe0db] : null;
    const headOf = (p: Pitch) => (guitarHead ? guitarHead[base >= 1920 * 2 ? 0 : base >= 1920 ? 0 : base >= 960 ? 1 : 2] : (part.percussion && drumHeadGlyph(pitchMidi(p), base)) || head);
    const infos = ev.pitches.map((p, i) => {
      const pos = staffIdx(part.percussion, p) - bottomIdx;
      return { i, p, pos, y: bottomY - pos * (SP / 2), disp: false };
    });
    // Displace the upper (stem up) or lower (stem down) head of adjacent seconds.
    const ordered = [...infos].sort((a, b) => (up ? a.pos - b.pos : b.pos - a.pos));
    ordered.forEach((n, idx) => {
      const prev = ordered[idx - 1];
      if (prev && Math.abs(n.pos - prev.pos) === 1 && !prev.disp) n.disp = true;
    });
    const anyDisp = infos.some((n) => n.disp);
    const headX = (n: (typeof infos)[number]) => (n.disp ? le.x + (up ? headW : -headW) : le.x);
    const minPos = Math.min(...infos.map((n) => n.pos));
    const maxPos = Math.max(...infos.map((n) => n.pos));
    const ledgers: number[] = [];
    for (let p = -2; p >= minPos; p -= 2) ledgers.push(bottomY - p * (SP / 2));
    for (let p = 10; p <= maxPos; p += 2) ledgers.push(bottomY - p * (SP / 2));

    const flags = le.pair ? 0 : flagsOf(base);
    const beamed = geo.tips.has(k);
    const hasStem = base < 1920;
    const topY = Math.min(...infos.map((n) => n.y));
    const botY = Math.max(...infos.map((n) => n.y));
    const sx = up ? le.x + headW - 0.6 : le.x + 0.6;
    const defaultLen = 3.5 * SP + Math.max(0, flags - 2) * 0.45 * SP;
    const tailY = up ? botY : topY;
    const tipY = beamed ? geo.tips.get(k)! : up ? topY - defaultLen : botY + defaultLen;
    const dotX = le.x + headW + 3 + (anyDisp && up ? headW : 0);
    const dotYs = [...new Set(infos.map((n) => (n.pos % 2 === 0 ? n.y - SP / 2 : n.y)))];

    // Ties to the next event (same measure, or first event of the next measure on this system).
    const sameLane = (l: LLane) => l.part === partIdx && l.voice === lane.voice;
    const sysIdx = props.layout.systems.indexOf(sys);
    const nextInSystem: LEvent | null = lane.events[k + 1] ?? sys.measures.find((x) => x.index === m.index + 1)?.lanes.find(sameLane)?.events[0] ?? null;
    // Tie that continues on the next system: drawn to the end of this one.
    const nextSys = props.layout.systems[sysIdx + 1];
    const nextAcross: LEvent | null =
      !nextInSystem && nextSys && nextSys.measures[0].index === m.index + 1 ? (nextSys.measures[0].lanes.find(sameLane)?.events[0] ?? null) : null;
    const next = nextInSystem ?? nextAcross;
    const ties = ev.tie
      ? infos
          .filter((n) => next !== null && next.ev.kind === "note" && next.ev.pitches.some((q) => pitchMidi(q) === pitchMidi(n.p)))
          .map((n) => {
            const below = infos.length === 1 ? up : n.i < infos.length / 2;
            const x1 = headX(n) + headW + 1;
            const x2 = nextInSystem ? Math.max(x1 + 10, nextInSystem.x - 2) : m.x + m.width - 4;
            const y = n.y + (below ? 3 : -3);
            const c = below ? 8 : -8;
            return `M ${x1} ${y} Q ${(x1 + x2) / 2} ${y + c} ${x2} ${y}`;
          })
      : [];

    // Tie arriving from the previous system: drawn from the start of this one.
    const prevSys = props.layout.systems[sysIdx - 1];
    const prevEv =
      k === 0 && m === sys.measures[0] && prevSys
        ? (() => {
            const lm = prevSys.measures[prevSys.measures.length - 1];
            return lm.index === m.index - 1 ? lm.lanes.find(sameLane)?.events.slice(-1)[0] : undefined;
          })()
        : undefined;
    const leadTies =
      prevEv && prevEv.ev.kind === "note" && prevEv.ev.tie
        ? infos
            .filter((n) => prevEv.ev.kind === "note" && prevEv.ev.pitches.some((q: Pitch) => pitchMidi(q) === pitchMidi(n.p)))
            .map((n) => {
              const below = infos.length === 1 ? up : n.i < infos.length / 2;
              const x1 = m.x + m.headerW + 2;
              const x2 = Math.max(x1 + 8, headX(n) - 3);
              const y = n.y + (below ? 3 : -3);
              return `M ${x1} ${y} Q ${(x1 + x2) / 2} ${y + (below ? 8 : -8)} ${x2} ${y}`;
            })
        : [];

    return (
      <g>
        {hl}
        {graceNotes(lane, le, m, top, botY, color)}
        <Show when={ev.arpeggio && infos.length > 1 && le.arpDx !== undefined}>{arpeggioLine(le.x + le.arpDx! - (anyDisp && !up ? headW : 0), topY - 5, botY + 5, ev.arpeggio!, color())}</Show>
        {(() => {
          // strokes through the stem (or over a note without one)
          const single = ev.tremolo && "single" in ev.tremolo ? ev.tremolo.single : 0;
          const cx = hasStem ? sx : le.x + headW / 2;
          const cy = !hasStem ? topY - 10 - single * 2.5 : up ? (topY + tipY) / 2 : (botY + tipY) / 2;
          return (
            <For each={[...Array(single).keys()]}>
              {(i) => {
                const y = cy + (i - (single - 1) / 2) * 5;
                return <line class="tremolo" x1={cx - 5.5} y1={y + 2} x2={cx + 5.5} y2={y - 2} stroke={color()} stroke-width={2.6} />;
              }}
            </For>
          );
        })()}
        {(() => {
          // beams between the two notes of a tremolo, drawn from the first
          if (le.pair !== "first" || !next || next.ev.kind !== "note") return null;
          const strokes = tremoloPair(ev, next.ev) ?? 0;
          const ys = next.ev.pitches.map((p) => top + STAFF_H + (next.dy ?? 0) - (staffIdx(part.percussion, p) - next.bottom) * (SP / 2));
          const x1 = hasStem ? sx : le.x + headW + 3;
          const x2 = hasStem ? (up ? next.x + headW - 0.6 : next.x + 0.6) : next.x - 3;
          const y1 = !hasStem ? (topY + botY) / 2 : tipY;
          const y2 = !hasStem ? (Math.min(...ys) + Math.max(...ys)) / 2 : up ? Math.min(...ys) - defaultLen : Math.max(...ys) + defaultLen;
          const toward = !hasStem ? 0 : up ? 1 : -1;
          return (
            <For each={[...Array(strokes).keys()]}>
              {(i) => {
                const off = toward ? toward * i * 6.5 : (i - (strokes - 1) / 2) * 6.5;
                const inset = 3 / (x2 - x1);
                return <line class="tremolo-beam" x1={x1 + 3} y1={y1 + off + (y2 - y1) * inset} x2={x2 - 3} y2={y2 + off - (y2 - y1) * inset} stroke={color()} stroke-width={3.4} />;
              }}
            </For>
          );
        })()}
        {(() => {
          if (!ev.gliss) return null;
          const from = infos.reduce((a, b) => (b.pos > a.pos ? b : a));
          const x1 = headX(from) + headW + (dots ? 10 : 3);
          // into the next system the line only reaches the end of this one
          if (!nextInSystem || nextInSystem.ev.kind !== "note") return !nextInSystem && next?.ev.kind === "note" ? glissLine(x1, from.y, Math.max(x1 + 14, m.x + m.width - 4), from.y, ev.gliss === "wavy", color()) : null;
          const to = Math.max(...nextInSystem.ev.pitches.map((p) => staffIdx(part.percussion, p)));
          const x2 = nextInSystem.x - 3 - (nextInSystem.accCols ? 10 * nextInSystem.accCols : 0);
          return glissLine(x1, from.y, Math.max(x1 + 10, x2), top + STAFF_H + (nextInSystem.dy ?? 0) - (to - nextInSystem.bottom) * (SP / 2), ev.gliss === "wavy", color());
        })()}
        <For each={ledgers}>
          {(ly) => (
            <line x1={le.x - 4 - (anyDisp && !up ? headW : 0)} x2={le.x + headW + 4 + (anyDisp && up ? headW : 0)} y1={ly} y2={ly} stroke={ownInk()} stroke-width={1.3} />
          )}
        </For>
        <For each={le.accs}>
          {(a) => (
            <text x={le.x - 13 - a.col * 10 - (anyDisp && !up ? headW : 0)} y={infos[a.pitchIndex].y} font-family="Bravura" font-size={FONT} fill={headColor(a.pitchIndex)}>
              {g(ACC_GLYPH[a.alter])}
            </text>
          )}
        </For>
        <Show when={hasStem}>
          <line x1={sx} x2={sx} y1={tailY} y2={tipY} stroke={color()} stroke-width={1.2} />
        </Show>
        <For each={infos}>
          {(n) => <text x={headX(n)} y={n.y} font-family="Bravura" font-size={FONT} fill={headColor(n.i)}>{g(headOf(n.p))}</text>}
        </For>
        <Show when={ev.figures}>
          <g class="figured-bass">
            <For each={ev.figures!.split(/\s+/)}>
              {(word, i) => {
                const m = /^(bb|b|n|#|x)?(\d{1,2})?([bn#x+\/])?(_)?$/.exec(word);
                if (!m) return null;
                const SIGN: Record<string, string> = { bb: "", b: "", n: "", "#": "", x: "" };
                const cx = le.x + headW / 2;
                const y = bottomY + 16 + i() * FIG_LINE;
                const suffix = m[3] ? (SIGN[m[3]] ? SIGN[m[3]] : m[3]) : "";
                return (
                  <>
                    <Show when={m[1]}><text x={cx - (m[2] ? 3 : 0)} y={y - 3} text-anchor={m[2] ? "end" : "middle"} font-family="Bravura" font-size="14" fill="var(--ink)">{SIGN[m[1]!]}</text></Show>
                    <Show when={m[2]}><text x={cx} y={y} text-anchor="middle" font-family="serif" font-size="12" fill="var(--ink)">{m[2]}</text></Show>
                    <Show when={suffix}><text x={cx + (m[2] ? 3 : 0)} y={m[3] && SIGN[m[3]] ? y - 3 : y} text-anchor={m[2] ? "start" : "middle"} font-family={SIGN[m[3]!] ? "Bravura" : "serif"} font-size={SIGN[m[3]!] ? "14" : "12"} fill="var(--ink)">{suffix}</text></Show>
                    <Show when={m[4]}><line x1={cx + 8} x2={le.slotX + le.slotW} y1={y - 3} y2={y - 3} stroke="var(--ink)" stroke-width={0.8} /></Show>
                  </>
                );
              }}
            </For>
          </g>
        </Show>
        <Show when={ev.fingers?.some((f) => f)}>
          <g class="fingering">
            <For each={infos}>
              {(n) => {
                const f = ev.fingers?.[n.i];
                if (!f) return null;
                const top = n.pos === maxPos;
                const bottom = n.pos === minPos;
                // the top note's finger over the chord, the bottom one under it, the ones between to the left
                const single = infos.length === 1;
                const above = single || top;
                const lift = !up && single && (ev.articulations ?? []).some((a) => !ORNAMENT_GLYPH[a]) ? 9 : 0;
                const x = !single && !top && !bottom ? headX(n) - 6 : headX(n) + headW / 2;
                const y = !single && !top && !bottom ? n.y + 3 : above ? topY - 10 - lift : botY + 15;
                return <text class="finger" x={x} y={y} text-anchor="middle" font-family="serif" font-size="10" fill="var(--ink)">{f}</text>;
              }}
            </For>
          </g>
        </Show>
        <Show when={drag()?.at === `${partIdx}:${lane.voice}:${m.index}:${ev.start}` && drag()}>
          {(d) => {
            // where the dragged head would land, with the ledger lines it would need
            const n = () => infos[d().index];
            const to = () => n().pos + d().steps;
            const lines = () => {
              const out: number[] = [];
              for (let p = -2; p >= to(); p -= 2) out.push(bottomY - p * (SP / 2));
              for (let p = 10; p <= to(); p += 2) out.push(bottomY - p * (SP / 2));
              return out;
            };
            return (
              <g class="drag-ghost" opacity={0.65} pointer-events="none">
                <For each={lines()}>{(ly) => <line x1={headX(n()) - 4} x2={headX(n()) + headW + 4} y1={ly} y2={ly} stroke="var(--accent)" stroke-width={1.3} />}</For>
                <text x={headX(n())} y={bottomY - to() * (SP / 2)} font-family="Bravura" font-size={FONT} fill="var(--accent)">{g(headOf(n().p))}</text>
              </g>
            );
          }}
        </Show>
        <Show when={flags > 0 && !beamed}>
          <text x={sx - 0.6} y={tipY} font-family="Bravura" font-size={FONT} fill={color()}>
            {g((up ? FLAG_UP : FLAG_DOWN)[flags])}
          </text>
        </Show>
        <For each={[...Array(dots).keys()]}>
          {(i) => (
            <For each={dotYs}>
              {(dy) => <text x={dotX + i * 5} y={dy} font-family="Bravura" font-size={FONT} fill={color()}>{g(0xe1e7)}</text>}
            </For>
          )}
        </For>
        <For each={leadTies}>{(d) => <path d={d} fill="none" stroke={color()} stroke-width={1.5} stroke-linecap="round" />}</For>
        <For each={ties}>{(d) => <path d={d} fill="none" stroke={color()} stroke-width={1.5} stroke-linecap="round" />}</For>
        <For each={(ev.articulations ?? []).filter((a) => ORNAMENT_GLYPH[a])}>
          {(a) => (
            <text x={le.x + headW / 2} y={Math.min(topY, bottomY - STAFF_H) - 8} text-anchor="middle" font-family="Bravura" font-size={FONT} fill={color()}>
              {g(ORNAMENT_GLYPH[a])}
            </text>
          )}
        </For>
        <For each={(ev.articulations ?? []).filter((a) => !ORNAMENT_GLYPH[a])}>
          {(a, ai) => {
            // Articulations sit on the side opposite to the stem, stacked outwards.
            const above = !up;
            const y = above ? topY - 9 - ai() * 7 : botY + 9 + ai() * 7;
            const glyph = ARTIC_GLYPH[a];
            return (
              <text x={le.x + headW / 2} y={y + (above ? 3 : 4)} text-anchor="middle" font-family="Bravura" font-size={FONT} fill={color()}>
                {g(glyph ? glyph[above ? 0 : 1] : 0x20)}
              </text>
            );
          }}
        </For>
        {(() => {
          // above the stem, the articulations and the ornaments that are already there
          const marks = ev.articulations ?? [];
          const signs = marks.filter((a) => !ORNAMENT_GLYPH[a]).length;
          const stemTop = hasStem && up ? Math.min(tipY, topY) : topY;
          const stemBottom = hasStem && !up ? Math.max(tipY, botY) : botY;
          const high = marks.some((a) => ORNAMENT_GLYPH[a]) ? Math.min(topY, bottomY - STAFF_H) - 20 : !up && signs ? topY - 9 - signs * 7 : stemTop;
          const low = up && signs ? botY + 9 + signs * 7 : stemBottom;
          return holdMarks(lane, le, le.x + headW / 2, top, high, low, color());
        })()}
        <For each={lyricCovers(props.score, partIdx, lane.voice).covered.get(`${m.index}:${ev.start}`) ?? []}>
          {([verse, last]) => (
            <line x1={le.slotX} x2={last ? le.x + headW + 2 : le.slotX + le.slotW} y1={bottomY + shift(keys.lyrics(partIdx, sysIdx)) + 47.5 + verse * LYRIC_LINE} y2={bottomY + shift(keys.lyrics(partIdx, sysIdx)) + 47.5 + verse * LYRIC_LINE} stroke="var(--ink)" stroke-width={0.8} />
          )}
        </For>
        <For each={ev.lyrics ?? []}>
          {(y) => (
            <>
              <Show when={lyricCovers(props.score, partIdx, lane.voice).origins.has(`${m.index}:${ev.start}:${y.verse}`)}>
                <line x1={le.x + headW / 2 + (y.text.length * LYRIC_CHAR_W) / 2 + 2} x2={le.slotX + le.slotW} y1={bottomY + shift(keys.lyrics(partIdx, sysIdx)) + 47.5 + y.verse * LYRIC_LINE} y2={bottomY + shift(keys.lyrics(partIdx, sysIdx)) + 47.5 + y.verse * LYRIC_LINE} stroke="var(--ink)" stroke-width={0.8} />
              </Show>
              <text class="lyric" x={le.x + headW / 2} y={bottomY + shift(keys.lyrics(partIdx, sysIdx)) + 46 + y.verse * LYRIC_LINE} text-anchor="middle" font-family="serif" font-size="12.5" fill="var(--ink)">{y.text}</text>
              <Show when={y.syllabic === "begin" || y.syllabic === "middle"}>
                <text x={(le.x + headW / 2 + (y.text.length * LYRIC_CHAR_W) / 2 + le.slotX + le.slotW + 4) / 2} y={bottomY + shift(keys.lyrics(partIdx, sysIdx)) + 46 + y.verse * LYRIC_LINE} text-anchor="middle" font-family="serif" font-size="12.5" fill="var(--ink)">-</text>
              </Show>
            </>
          )}
        </For>
        <Show when={ev.dynamic}>
          <text class="dynamic" x={le.x - 2 + (adjustOf(ev, "dynamic").x ?? 0)} y={bottomY + 31 + (adjustOf(ev, "dynamic").y ?? 0) + shift(keys.dynamics(partIdx, sysIdx))} font-family="Bravura" font-size={FONT} fill={look(adjustOf(ev, "dynamic"), !!props.printMode).ink}>{dynamicText(ev.dynamic!)}</text>
        </Show>
      </g>
    );
  };

  /** Number (and bracket when the group is not beamed) for every tuplet group of a lane. */
  const tupletMarks = (lane: LLane, top: number, geo: BeamGeo) => {
    const part = props.score.parts[lane.part];
    const bottomY = top + STAFF_H;
    const groups = new Map<string, number[]>();
    lane.events.forEach((le, k) => {
      const t = le.ev.tuplet;
      if (!t) return;
      const key = `${t.actual}:${t.normal}:${t.start}`;
      const list = groups.get(key) ?? [];
      list.push(k);
      groups.set(key, list);
    });
    return [...groups.values()].map((idxs) => {
      const evs = idxs.map((k) => lane.events[k]);
      const t = evs[0].ev.tuplet!;
      const firstNote = evs.find((le) => le.ev.kind === "note");
      const up = lane.multi ? lane.voice % 2 === 0 : (firstNote?.stemUp ?? true);
      const tops: number[] = [];
      const bots: number[] = [];
      idxs.forEach((k) => {
        const le = lane.events[k];
        if (le.ev.kind !== "note") {
          tops.push(top + SP);
          bots.push(top + 3 * SP);
          return;
        }
        const ys = le.ev.pitches.map((p) => bottomY + (le.dy ?? 0) - (staffIdx(part.percussion, p) - le.bottom) * (SP / 2));
        const topY = Math.min(...ys);
        const botY = Math.max(...ys);
        const stem = baseOf(notatedTicks(le.ev)).base < 1920;
        const tip = geo.tips.get(k) ?? (le.stemUp ? topY - 3.5 * SP : botY + 3.5 * SP);
        tops.push(stem && le.stemUp ? Math.min(topY, tip) : topY);
        bots.push(stem && !le.stemUp ? Math.max(botY, tip) : botY);
      });
      let yb = up ? Math.min(...tops) - 8 : Math.max(...bots) + 8;
      yb = up ? Math.min(yb, top - 6) : Math.max(yb, bottomY + 6);
      const x1 = evs[0].x - 2;
      const x2 = evs[evs.length - 1].x + HEAD_W + 2;
      const xc = (x1 + x2) / 2;
      const beamed = lane.beams.some((b) => b.from <= idxs[0] && b.to >= idxs[idxs.length - 1]);
      const cy = up || beamed ? yb : yb + 4;
      const hook = up ? 5 : -5;
      return (
        <g>
          <Show when={!beamed}>
            <path d={`M ${x1} ${cy + hook} L ${x1} ${cy} L ${xc - 9} ${cy} M ${xc + 9} ${cy} L ${x2} ${cy} L ${x2} ${cy + hook}`} fill="none" stroke="var(--ink)" stroke-width={1} />
          </Show>
          <text x={xc} y={cy + 5} text-anchor="middle" font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe880 + t.actual)}</text>
        </g>
      );
    });
  };

  // ---- slurs and hairpins ---------------------------------------------------
  interface EvGeom {
    x: number;
    yTop: number;
    yBot: number;
    up: boolean;
    sys: number;
  }
  const geometry = createMemo(() => {
    const events = new Map<string, EvGeom>();
    const measures = new Map<number, { sys: number; x: number; w: number; h: number; first: boolean }>();
    props.layout.systems.forEach((sys, si) => {
      const tops = props.layout.staffTops(sys);
      sys.measures.forEach((m) => {
        measures.set(m.index, { sys: si, x: m.x, w: m.width, h: m.headerW, first: m.firstInSystem });
        for (const own of m.lanes) {
          const lane = crossLane(own, tops);
          const part = props.score.parts[lane.part];
          const top = tops[lane.part];
          const bottomY = top + STAFF_H;
          for (const le of lane.events) {
            let yTop = top + 2 * SP;
            let yBot = yTop;
            if (le.ev.kind === "note") {
              const ys = le.ev.pitches.map((p) => bottomY + (le.dy ?? 0) - (staffIdx(part.percussion, p) - le.bottom) * (SP / 2));
              yTop = Math.min(...ys);
              yBot = Math.max(...ys);
            }
            events.set(`${lane.part}:${lane.voice}:${m.index}:${le.ev.start}`, { x: le.x, yTop, yBot, up: le.stemUp, sys: si });
          }
        }
      });
    });
    return { events, measures };
  });

  const evAt = (part: number, voice: number, pos: SpPos): EvGeom | undefined => {
    const m = props.score.parts[part]?.measures[pos.measure];
    const e = (m ? voiceEvents(m, voice) : null)?.find((x) => x.start <= pos.tick && pos.tick < x.start + x.ticks);
    return e ? geometry().events.get(`${part}:${voice}:${pos.measure}:${e.start}`) : undefined;
  };
  const sysEdges = (si: number) => {
    const ms = props.layout.systems[si].measures;
    const first = ms[0];
    const last = ms[ms.length - 1];
    return { left: first.x + first.headerW + 8, right: last.x + last.width - 6 };
  };

  /** Invisible copies of the marks, on top of everything, that can be clicked (not while entering notes). */
  const markHits = () => {
    const pick = (mark: Mark) => (e: MouseEvent) => {
      e.stopPropagation();
      props.onMark!(mark);
      if (e.button === 0 && mark.type !== "frame") dragMark(e, mark);
    };
    /** Drag the mark picked: it follows the pointer and is moved where it is let go. */
    const dragMark = (e: MouseEvent, mark: Mark) => {
      const el = e.currentTarget as SVGGraphicsElement;
      const scale = el.ownerSVGElement?.getScreenCTM()?.a || 1;
      let dx = 0;
      let dy = 0;
      const move = (ev: MouseEvent) => {
        dx = Math.round((ev.clientX - e.clientX) / scale);
        dy = Math.round((ev.clientY - e.clientY) / scale);
        el.setAttribute("transform", `translate(${dx} ${dy})`);
      };
      const up = () => {
        window.removeEventListener("mousemove", move);
        window.removeEventListener("mouseup", up);
        el.removeAttribute("transform");
        // a click is not a drag
        if (Math.abs(dx) + Math.abs(dy) > 3) props.onMoveMark?.(mark, dx, dy);
      };
      window.addEventListener("mousemove", move);
      window.addEventListener("mouseup", up);
    };
    const selected = (mark: Mark) => sameMark(props.mark, mark) && mark.type === props.mark!.type;
    /** Dynamics and staff texts, placed like the ones drawn with their events. */
    const texts = () => {
      const out: { mark: Mark; x: number; y: number; w: number; h: number }[] = [];
      for (const [key, g] of geometry().events) {
        const [part, voice, measure, start] = key.split(":").map(Number);
        const ref = { part, voice, measure, start };
        const ev = findEvent(props.score, ref);
        if (!ev || (!ev.dynamic && !ev.text && !ev.expression && !ev.system_text)) continue;
        const p = props.score.parts[part];
        const top = props.layout.staffTops(props.layout.systems[g.sys])[part];
        const dx = (of: "dynamic" | "text" | "expression" | "system") => adjustOf(ev, of).x ?? 0;
        const dy = (of: "dynamic" | "text" | "expression" | "system") => adjustOf(ev, of).y ?? 0;
        if (ev.dynamic) out.push({ mark: { type: "dynamic", ref }, x: g.x - 4 + dx("dynamic"), y: dy("dynamic") + top + STAFF_H + 19 + shift(keys.dynamics(part, g.sys)) + (p.tab_only ? TAB_LYRIC_DY : 0), w: 12 + ev.dynamic.length * 10, h: 20 });
        if (ev.text) {
          const textY = p.tab_only && p.tuning ? top + (STAFF_H - tabHeight(p.tuning.length)) / 2 - 18 : top - 14;
          out.push({ mark: { type: "text", ref }, x: g.x - 4 + dx("text"), y: dy("text") + textY + shift(keys.event("text", part, voice, measure, start)) - 11, w: 8 + ev.text.length * 6.5, h: 15 });
        }
        if (ev.expression) out.push({ mark: { type: "expression", ref }, x: g.x - 4 + dx("expression") + (ev.dynamic ? 12 + ev.dynamic.length * 10 : 0), y: dy("expression") + top + STAFF_H + 23 + shift(keys.event("expr", part, voice, measure, start)), w: 8 + ev.expression.length * 6.5, h: 15 });
        if (ev.system_text) {
          const first = props.layout.staffTops(props.layout.systems[g.sys])[0];
          out.push({ mark: { type: "system", ref }, x: g.x - 4 + dx("system"), y: dy("system") + first + headY(props.score) + shift(keys.head(measure)) - 12, w: 8 + ev.system_text.length * 7.5, h: 16 });
        }
      }
      for (const sys of props.layout.systems) {
        if (sys.hidden || !sys.frame) continue;
        const x = props.layout.left ?? 30;
        out.push({ mark: { type: "frame", measure: sys.frame.measure }, x, y: frameTop(sys), w: props.layout.width - x - (props.layout.right ?? 30), h: sys.frame.height });
      }
      // rehearsal marks, over the first staff
      for (const [index, box] of geometry().measures) {
        const measure = props.score.parts[0]?.measures[index];
        if (!measure?.rehearsal) continue;
        const how = measure.rehearsal_adjust ?? {};
        const first = props.layout.staffTops(props.layout.systems[box.sys])[0];
        out.push({ mark: { type: "rehearsal", measure: index }, x: box.x + (how.x ?? 0), y: first + headY(props.score) + shift(keys.head(index)) - 15 + (how.y ?? 0), w: rehearsalWidth(measure.rehearsal), h: 20 });
      }
      return out;
    };
    return (
      <g class="mark-hits" classList={{ off: props.inputMode }}>
        <For each={props.score.parts}>
          {(p, pi) => (
            <For each={p.spanners ?? []}>
              {(sp) => {
                const mark: Mark = { type: "spanner", part: pi(), spanner: sp };
                return <g class="mark-line" classList={{ on: selected(mark) }} onMouseDown={pick(mark)}>{renderSpanner(pi(), sp)}</g>;
              }}
            </For>
          )}
        </For>
        <For each={texts()}>{(t) => <rect class="mark-box" classList={{ on: selected(t.mark) }} x={t.x} y={t.y} width={t.w} height={t.h} rx={3} onMouseDown={pick(t.mark)} />}</For>
      </g>
    );
  };

  /** Wavy line of a trill. */
  const wavy = (x1: number, x2: number, y: number) => {
    let d = `M ${x1} ${y}`;
    for (let x = x1 + 2; x <= x2; x += 2) d += ` L ${x} ${y + 2.5 * Math.sin(((x - x1) / 8) * 2 * Math.PI)}`;
    return d;
  };

  /** Indices of the systems strictly between two systems (what a spanner crosses without starting or ending in). */
  const between = (a: number, b: number) => Array.from({ length: Math.max(0, b - a - 1) }, (_, i) => a + 1 + i);

  const arc = (x1: number, y1: number, x2: number, y2: number, below: boolean, height?: number) => {
    const dx = Math.max(x2 - x1, 8);
    const h = (below ? 1 : -1) * (height ?? slurHeight(x1, x2));
    return `M ${x1} ${y1} C ${x1 + dx * 0.2} ${y1 + h}, ${x2 - dx * 0.2} ${y2 + h}, ${x2} ${y2}`;
  };

  /** First/second ending bracket above the first staff, split over systems when needed. */
  const renderVolta = (sp: Spanner, ink: string) => {
    const g = geometry();
    const last = sp.end.tick === 0 && sp.end.measure > sp.start.measure ? sp.end.measure - 1 : sp.end.measure;
    const nums = [1, 2, 3, 4, 5, 6, 7, 8].filter((n) => ((sp.endings ?? 0) & (1 << (n - 1))) !== 0);
    const label = nums.length ? nums.join(", ") + "." : "";
    const closed = (props.score.parts[0].measures[last]?.end_repeat ?? 0) > 0;
    const segs: { sys: number; x1: number; x2: number; first: boolean; end: boolean }[] = [];
    for (let m = sp.start.measure; m <= last; m++) {
      const b = g.measures.get(m);
      if (!b) continue;
      const seg = segs.find((s) => s.sys === b.sys);
      const left = m === sp.start.measure ? b.x : b.first ? b.x + b.h : b.x;
      if (seg) seg.x2 = b.x + b.w;
      else segs.push({ sys: b.sys, x1: left, x2: b.x + b.w, first: m === sp.start.measure, end: false });
    }
    if (segs.length) segs[segs.length - 1].end = true;
    return (
      <For each={segs}>
        {(s) => {
          const y = props.layout.staffTops(props.layout.systems[s.sys])[0] - 40 + shift(keys.line(0, (props.score.parts[0].spanners ?? []).indexOf(sp), s.sys));
          const d = `${s.first ? `M ${s.x1 + 2} ${y + 12} L ${s.x1 + 2} ${y}` : `M ${s.x1 + 2} ${y}`} L ${s.x2 - 2} ${y}${s.end && closed ? ` L ${s.x2 - 2} ${y + 12}` : ""}`;
          return (
            <g>
              <path d={d} fill="none" stroke={ink} stroke-width={1} />
              <Show when={s.first}>
                <text x={s.x1 + 7} y={y + 12} font-size="11" font-family="system-ui" fill={ink}>{label}</text>
              </Show>
            </g>
          );
        }}
      </For>
    );
  };

  /** Octave lines (8va...) and pedal: a label, a dashed or solid line and a hook at the end. */
  const renderLine = (pi: number, sp: Spanner, a: EvGeom) => {
    const g = geometry();
    const endLen = measureLen(props.score, sp.end.measure);
    const endBox = g.measures.get(sp.end.measure);
    let endX: number;
    let endSys: number;
    if (sp.end.tick >= endLen) {
      if (!endBox) return null;
      endX = endBox.x + endBox.w - 5;
      endSys = endBox.sys;
    } else {
      const b = evAt(pi, sp.voice, sp.end);
      if (!b) return null;
      endX = b.x - 3;
      endSys = b.sys;
    }
    const pedal = sp.kind === "pedal";
    const word = sp.kind === "ritardando" ? "rit." : sp.kind === "accelerando" ? "accel." : null;
    const trill = sp.kind === "trill";
    const above = sp.kind === "ottava8va" || sp.kind === "ottava15ma" || trill || !!word;
    const topOf = (si: number) => props.layout.staffTops(props.layout.systems[si])[pi];
    const index = (props.score.parts[pi].spanners ?? []).indexOf(sp);
    const how = sp.adjust ?? {};
    const ink = look(how, !!props.printMode).ink;
    endX += how.x2 ?? 0;
    const yLine = (si: number) => (pedal ? topOf(si) + STAFF_H + 52 : trill ? topOf(si) - 14 : above ? topOf(si) - 20 : topOf(si) + STAFF_H + 40) + shift(keys.line(pi, index, si));
    const label = trill ? 0xe566 : pedal ? 0xe650 : ({ ottava8va: 0xe511, ottava8vb: 0xe512, ottava15ma: 0xe515, ottava15mb: 0xe516 } as Record<string, number>)[sp.kind];
    const hook = above ? 6 : -6; // towards the staff
    const labelW = word ? word.length * 6 + 6 : trill ? 22 : pedal ? 28 : sp.kind.includes("15") ? 30 : 24;
    const segs =
      a.sys === endSys
        ? [{ x1: a.x - 2, x2: endX, y: yLine(a.sys), label: true, hook: true, rise: how.y2 ?? 0 }]
        : [
            { x1: a.x - 2, x2: sysEdges(a.sys).right, y: yLine(a.sys), label: true, hook: false },
            ...between(a.sys, endSys).map((si) => ({ x1: sysEdges(si).left, x2: sysEdges(si).right, y: yLine(si), label: false, hook: false })),
            { x1: sysEdges(endSys).left, x2: endX, y: yLine(endSys) + (how.y2 ?? 0), label: false, hook: true },
          ];
    return (
      <For each={segs}>
        {(s) => (
          <g>
            <Show when={s.label}>
              {word ? (
                <text class="tempo-line" x={s.x1} y={s.y + 4} font-family="serif" font-style="italic" font-weight="700" font-size="13" fill={ink}>{word}</text>
              ) : (
                <text x={s.x1} y={s.y + (above ? 5 : pedal ? 4 : 6)} font-family="Bravura" font-size={FONT} fill={ink}>{g2(label)}</text>
              )}
            </Show>
            <path
              d={trill ? wavy(s.x1 + (s.label ? labelW : 0), s.x2, s.y) : `M ${s.x1 + (s.label ? labelW : 0)} ${s.y} L ${s.x2} ${s.y + ("rise" in s ? s.rise! : 0)}${s.hook ? ` L ${s.x2} ${s.y + ("rise" in s ? s.rise! : 0) + hook}` : ""}`}
              fill="none"
              stroke={ink}
              stroke-width={trill ? 1.4 : 1}
              stroke-dasharray={pedal || trill ? undefined : "4 3"}
            />
          </g>
        )}
      </For>
    );
  };

  /** A line or slur where it was put by hand. */
  const renderSpanner = (pi: number, sp: Spanner) => {
    if (sp.adjust?.hidden && props.printMode) return null;
    // in the view of a part, only its own lines (and the endings, which are everybody's)
    if (sp.kind !== "volta" && props.layout.only && !props.layout.only.includes(pi)) return null;
    return <g class="spanner" transform={`translate(${sp.adjust?.x ?? 0} ${sp.adjust?.y ?? 0})`}>{drawSpanner(pi, sp)}</g>;
  };

  const drawSpanner = (pi: number, sp: Spanner) => {
    const how = sp.adjust ?? {};
    const ink = look(how, !!props.printMode).ink;
    const a = evAt(pi, sp.voice, sp.start);
    if (!a) return null;
    if (sp.kind === "slur") {
      const b = evAt(pi, sp.voice, sp.end);
      if (!b) return null;
      const below = a.up;
      const ya = below ? a.yBot + 5 : a.yTop - 5;
      const yb = (below ? b.yBot + 5 : b.yTop - 5) + (how.y2 ?? 0);
      const x1 = a.x + HEAD_W / 2;
      const x2 = b.x + HEAD_W / 2 + (how.x2 ?? 0);
      const bent = (height: number) => height + (how.bulge ?? 0);
      const midY = (si: number) => props.layout.staffTops(props.layout.systems[si])[pi] + (below ? STAFF_H + 8 : -8);
      const paths =
        a.sys === b.sys
          ? [arc(x1, ya, x2, yb, below, bent(props.layout.slurs?.get(keys.slur(pi, (props.score.parts[pi].spanners ?? []).indexOf(sp))) ?? slurHeight(x1, x2)))]
          : [
              arc(x1, ya, sysEdges(a.sys).right, ya, below),
              ...between(a.sys, b.sys).map((si) => arc(sysEdges(si).left, midY(si), sysEdges(si).right, midY(si), below)),
              arc(sysEdges(b.sys).left, yb, x2, yb, below),
            ];
      // the tablature staff shows the slur above its own lines (alone when the standard staff is hidden)
      const part = props.score.parts[pi];
      const tabTop = (si: number) => {
        const top = props.layout.staffTops(props.layout.systems[si])[pi];
        return part.tab_only ? top + (STAFF_H - tabHeight(part.tuning!.length)) / 2 : top + props.layout.tabDy;
      };
      const tabPaths =
        part.tuning && !part.percussion
          ? a.sys === b.sys
            ? [arc(a.x + 5, tabTop(a.sys) - 6, b.x + 5, tabTop(b.sys) - 6, false)]
            : [
                arc(a.x + 5, tabTop(a.sys) - 6, sysEdges(a.sys).right, tabTop(a.sys) - 6, false),
                ...between(a.sys, b.sys).map((si) => arc(sysEdges(si).left, tabTop(si) - 6, sysEdges(si).right, tabTop(si) - 6, false)),
                arc(sysEdges(b.sys).left, tabTop(b.sys) - 6, b.x + 5, tabTop(b.sys) - 6, false),
              ]
          : [];
      return (
        <>
          <For each={part.tab_only ? [] : paths}>{(d) => <path class="slur" d={d} fill="none" stroke={ink} stroke-width={1.6} stroke-linecap="round" />}</For>
          <For each={tabPaths}>{(d) => <path d={d} fill="none" stroke={ink} stroke-width={1.3} stroke-linecap="round" />}</For>
        </>
      );
    }
    if (sp.kind === "volta") return pi === 0 ? renderVolta(sp, ink) : null;
    if (sp.kind !== "crescendo" && sp.kind !== "decrescendo") return renderLine(pi, sp, a);
    // hairpin
    const g = geometry();
    const endLen = measureLen(props.score, sp.end.measure);
    const endBox = g.measures.get(sp.end.measure);
    let endX: number;
    let endSys: number;
    if (sp.end.tick >= endLen) {
      if (!endBox) return null;
      endX = endBox.x + endBox.w - 5;
      endSys = endBox.sys;
    } else {
      const b = evAt(pi, sp.voice, sp.end);
      if (!b) return null;
      endX = b.x - 3;
      endSys = b.sys;
    }
    const ySys = (si: number) => props.layout.staffTops(props.layout.systems[si])[pi] + STAFF_H + 26 + shift(keys.dynamics(pi, si)) + (props.score.parts[pi].tab_only ? TAB_LYRIC_DY + 6 : 0);
    const half = 6;
    endX += how.x2 ?? 0;
    const wedge = (x1: number, x2: number, y: number, h1: number, h2: number, rise = 0) => [
      `M ${x1} ${y - h1} L ${x2} ${y + rise - h2}`,
      `M ${x1} ${y + h1} L ${x2} ${y + rise + h2}`,
    ];
    const grow = sp.kind === "crescendo";
    const [h0, h1] = grow ? [0, half] : [half, 0];
    // a dynamic written where the hairpin starts takes the first bit of it
    const startDynamic = findEvent(props.score, { part: pi, voice: sp.voice, measure: sp.start.measure, start: sp.start.tick })?.dynamic;
    const x1 = startDynamic ? Math.min(a.x + 12 + startDynamic.length * 10, endSys === a.sys ? endX - 14 : Infinity) : a.x;
    // over several systems the opening is spread evenly over them
    const nSys = endSys - a.sys + 1;
    const hAt = (t: number) => h0 + (h1 - h0) * t;
    const segs =
      a.sys === endSys
        ? wedge(x1, endX, ySys(a.sys), h0, h1, how.y2 ?? 0)
        : Array.from({ length: nSys }, (_, i) => {
            const si = a.sys + i;
            return wedge(i === 0 ? x1 : sysEdges(si).left, i === nSys - 1 ? endX : sysEdges(si).right, ySys(si), hAt(i / nSys), hAt((i + 1) / nSys), i === nSys - 1 ? (how.y2 ?? 0) : 0);
          }).flat();
    return <For each={segs}>{(d) => <path class="hairpin" d={d} fill="none" stroke={ink} stroke-width={1.1} />}</For>;
  };

  /** Rhythm of a tablature-only part: stems and beams under the staff, rests, and the cursor / playback highlight. */
  const tabRhythm = (pi: number, top: number, ty: number, n: number, sys: LSystem) => {
    const bottom = ty + tabHeight(n);
    const lyricY = top + STAFF_H + TAB_LYRIC_DY;
    const stemEnd = bottom + 22;
    const flagsOf = (e: EventData) => {
      if (e.kind !== "note") return 0;
      const { base } = baseOf(notatedTicks(e));
      return base >= 480 ? 0 : base === 240 ? 1 : base === 120 ? 2 : base === 60 ? 3 : 4;
    };
    return (
      <For each={sys.measures}>
        {(m) => (
          <For each={m.lanes.filter((l) => l.part === pi)}>
            {(lane) => {
              const evs = lane.events;
              const sx = (le: LEvent) => le.x + 5;
              // beams: runs of neighbouring notes of the same beat with at least `l` flags; a lone one gets a flag
              const lines: { x1: number; y1: number; x2: number; y2: number }[] = [];
              for (let l = 1; l <= 4; l++) {
                let i = 0;
                while (i < evs.length) {
                  if (flagsOf(evs[i].ev) < l) {
                    i++;
                    continue;
                  }
                  let j = i;
                  while (j + 1 < evs.length && flagsOf(evs[j + 1].ev) >= l && Math.floor(evs[j + 1].ev.start / PPQ) === Math.floor(evs[i].ev.start / PPQ)) j++;
                  const y = stemEnd - (l - 1) * 3.5;
                  if (j > i) lines.push({ x1: sx(evs[i]), y1: y, x2: sx(evs[j]), y2: y });
                  else lines.push({ x1: sx(evs[i]), y1: y, x2: sx(evs[i]) + 5, y2: y - 6 });
                  i = j + 1;
                }
              }
              // tuplets: the number goes under the stems of each group
              const tupletGroups: { x1: number; x2: number; n: number; key: string }[] = [];
              for (const le of evs) {
                const t = le.ev.tuplet;
                if (!t) continue;
                const key = `${t.start}:${t.actual}`;
                const last = tupletGroups[tupletGroups.length - 1];
                if (last && last.key === key) last.x2 = sx(le);
                else tupletGroups.push({ x1: sx(le), x2: sx(le), n: t.actual, key });
              }
              return (
                <g>
                  <For each={evs}>
                    {(le) => {
                      const ev = le.ev;
                      const { base, dots } = baseOf(notatedTicks(ev));
                      const sel = () => {
                        const s = props.selection;
                        if (s?.lanes.has(`${pi}:${lane.voice}`)) return s.keys.has(`${pi}:${lane.voice}:${m.index}:${ev.start}`);
                        return props.cursor.part === pi && props.cursor.voice === lane.voice && props.cursor.m === m.index && props.cursor.start === ev.start;
                      };
                      const playing = () => props.playing === `${m.index}:${ev.start}`;
                      const full = ev.kind === "rest" && ev.start === 0 && ev.ticks === measureLen(props.score, m.index);
                      const cx = full ? m.x + m.headerW + (m.width - m.headerW) / 2 - 6 : le.x;
                      const restBase = full ? 1920 : base;
                      return (
                        <g>
                          <Show when={sel() || playing()}>
                            <rect x={le.slotX - 2} y={ty - 12} width={Math.max(le.slotW, 8)} height={tabHeight(n) + 40} rx={4} fill={playing() ? "var(--play)" : "var(--accent)"} opacity={0.14} pointer-events="none" />
                          </Show>
                          <Show when={ev.kind === "note" && base < 1920}>
                            <line x1={sx(le)} x2={sx(le)} y1={bottom + 3} y2={stemEnd} stroke="var(--ink)" stroke-width={1} />
                          </Show>
                          <For each={ev.kind === "note" ? [...Array(dots).keys()] : []}>
                            {(i) => <circle cx={sx(le) + 4 + i * 4} cy={stemEnd - 3} r={1.4} fill="var(--ink)" />}
                          </For>
                          <Show when={ev.kind === "rest"}>
                            <text x={cx} y={ty + tabHeight(n) / 2 + (restBase >= 1920 ? -SP : 0)} font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(REST_GLYPH[restBase] ?? REST_GLYPH[480])}</text>
                          </Show>
                          <Show when={ev.text}>
                            <text x={le.x - 2 + (adjustOf(ev, "text").x ?? 0)} y={ty - 18 + (adjustOf(ev, "text").y ?? 0)} {...textAttrs(props.score, "staff", adjustOf(ev, "text"))} fill={look(adjustOf(ev, "text"), !!props.printMode).ink}>{ev.text}</text>
                          </Show>
                          <Show when={ev.dynamic}>
                            <text x={le.x - 2} y={top + STAFF_H + 31 + TAB_LYRIC_DY} font-family="Bravura" font-size={FONT} fill="var(--ink)">{dynamicText(ev.dynamic!)}</text>
                          </Show>
                          <For each={lyricCovers(props.score, pi, lane.voice).covered.get(`${m.index}:${ev.start}`) ?? []}>
                            {([verse, last]) => (
                              <line x1={le.slotX} x2={last ? le.x + HEAD_W + 2 : le.slotX + le.slotW} y1={lyricY + 47.5 + verse * LYRIC_LINE} y2={lyricY + 47.5 + verse * LYRIC_LINE} stroke="var(--ink)" stroke-width={0.8} />
                            )}
                          </For>
                          <For each={ev.lyrics ?? []}>
                            {(y) => (
                              <>
                                <Show when={lyricCovers(props.score, pi, lane.voice).origins.has(`${m.index}:${ev.start}:${y.verse}`)}>
                                  <line x1={le.x + HEAD_W / 2 + (y.text.length * LYRIC_CHAR_W) / 2 + 2} x2={le.slotX + le.slotW} y1={lyricY + 47.5 + y.verse * LYRIC_LINE} y2={lyricY + 47.5 + y.verse * LYRIC_LINE} stroke="var(--ink)" stroke-width={0.8} />
                                </Show>
                                <text x={le.x + HEAD_W / 2} y={lyricY + 46 + y.verse * LYRIC_LINE} text-anchor="middle" font-family="serif" font-size="12.5" fill="var(--ink)">{y.text}</text>
                                <Show when={y.syllabic === "begin" || y.syllabic === "middle"}>
                                  <text x={(le.x + HEAD_W / 2 + (y.text.length * LYRIC_CHAR_W) / 2 + le.slotX + le.slotW + 4) / 2} y={lyricY + 46 + y.verse * LYRIC_LINE} text-anchor="middle" font-family="serif" font-size="12.5" fill="var(--ink)">-</text>
                                </Show>
                              </>
                            )}
                          </For>
                        </g>
                      );
                    }}
                  </For>
                  <For each={lines}>{(l) => <line x1={l.x1} y1={l.y1} x2={l.x2} y2={l.y2} stroke="var(--ink)" stroke-width={2} />}</For>
                  <For each={tupletGroups}>
                    {(t) => <text x={(t.x1 + t.x2) / 2} y={stemEnd + 11} text-anchor="middle" font-family="serif" font-style="italic" font-size="11" fill="var(--ink)">{t.n}</text>}
                  </For>
                </g>
              );
            }}
          </For>
        )}
      </For>
    );
  };

  /** Ties between equal frets and guitar techniques (hammer-on / pull-off, slide, bend) of the note `le` of a tablature staff. */
  const tabMarks = (pi: number, lane: LLane, k: number, le: LEvent, m: LMeasure, sys: LSystem, lineY: (string: number) => number, positions: Map<string, ({ string: number; fret: number } | null)[]>) => {
    const ev = le.ev;
    if (ev.kind !== "note") return null;
    const mine = positions.get(`${m.index}:${ev.start}`) ?? [];
    const placed = mine.flatMap((f, i) => (f ? [{ f, i }] : []));
    if (!placed.length) return null;
    const sameMeasure = lane.events[k + 1];
    const nle = sameMeasure ?? sys.measures.find((x) => x.index === m.index + 1)?.lanes.find((l) => l.part === pi && l.voice === lane.voice)?.events[0] ?? null;
    const nIdx = sameMeasure ? m.index : m.index + 1;
    const nEv = nle && nle.ev.kind === "note" ? nle.ev : null;
    const nFrets = nEv ? (positions.get(`${nIdx}:${nEv.start}`) ?? []) : [];
    const x1 = le.x + 5;
    const x2 = nle ? nle.x + 5 : x1 + 22;
    // a note that ends the system and the one that continues it on the next: ties and slurs cross the system break
    const sysIdx = props.layout.systems.indexOf(sys);
    const sameLane = (l: LLane) => l.part === pi && l.voice === lane.voice;
    const nextSys = props.layout.systems[sysIdx + 1];
    const acrossLe = !nle && nextSys && nextSys.measures[0].index === m.index + 1 ? (nextSys.measures[0].lanes.find(sameLane)?.events[0] ?? null) : null;
    const acrossEv = acrossLe && acrossLe.ev.kind === "note" ? acrossLe.ev : null;
    const prevSys = props.layout.systems[sysIdx - 1];
    const prevLe =
      k === 0 && m === sys.measures[0] && prevSys
        ? (() => {
            const lm = prevSys.measures[prevSys.measures.length - 1];
            return lm.index === m.index - 1 ? lm.lanes.find(sameLane)?.events.slice(-1)[0] : undefined;
          })()
        : undefined;
    const prevEv = prevLe && prevLe.ev.kind === "note" ? prevLe.ev : null;
    const top = placed[placed.length - 1]; // the highest pitch carries the technique
    const yMine = lineY(top.f.string);
    const nTop = nFrets.flatMap((f) => (f ? [f] : [])).slice(-1)[0];
    const yNext = nTop ? lineY(nTop.string) : yMine;
    const mids = (e: EventData) => (e.kind === "note" ? (e.snd ?? e.pitches.map(pitchMidi)) : []);
    const myMidi = Math.max(...mids(ev));
    const nextMidi = nEv ? Math.max(...mids(nEv)) : myMidi;
    const out: any[] = [];
    // ties: an arc over the line of every tied pitch that continues in the next note
    if (ev.tie && nEv) {
      const nm = mids(nEv);
      const m0 = mids(ev);
      for (const p of placed) {
        if (!nm.includes(m0[p.i])) continue;
        const y = lineY(p.f.string) - 5;
        out.push(<path d={`M ${x1 + 5} ${y} Q ${(x1 + x2) / 2 + 2} ${y - 7} ${x2 - 3} ${y}`} fill="none" stroke="var(--ink)" stroke-width={1.1} stroke-linecap="round" />);
      }
    }
    // tie leaving the system: an arc to its end; tie arriving from the previous one: an arc from its start
    if (ev.tie && acrossEv) {
      const nm = mids(acrossEv);
      const m0 = mids(ev);
      for (const p of placed) {
        if (!nm.includes(m0[p.i])) continue;
        const y = lineY(p.f.string) - 5;
        const xe = m.x + m.width - 4;
        out.push(<path d={`M ${x1 + 5} ${y} Q ${(x1 + xe) / 2 + 2} ${y - 7} ${xe} ${y}`} fill="none" stroke="var(--ink)" stroke-width={1.1} stroke-linecap="round" />);
      }
    }
    if (prevEv && prevEv.tie) {
      const pm = mids(prevEv);
      const m0 = mids(ev);
      for (const p of placed) {
        if (!pm.includes(m0[p.i])) continue;
        const y = lineY(p.f.string) - 5;
        const xs = m.x + m.headerW + 2;
        out.push(<path d={`M ${xs} ${y} Q ${(xs + x1) / 2 + 2} ${y - 7} ${x1 - 1} ${y}`} fill="none" stroke="var(--ink)" stroke-width={1.1} stroke-linecap="round" />);
      }
    }
    const tech = ev.tech;
    if (tech === "hammer" && nEv) {
      const yA = Math.min(yMine, yNext) - 8;
      const xm = (x1 + x2) / 2 + 2;
      out.push(<path d={`M ${x1 + 4} ${yA} Q ${xm} ${yA - 9} ${x2 + 2} ${yA}`} fill="none" stroke="var(--ink)" stroke-width={1.1} stroke-linecap="round" />);
      out.push(<text x={xm} y={yA - 6} text-anchor="middle" font-family="serif" font-style="italic" font-size="9" fill="var(--ink)">{nextMidi >= myMidi ? "H" : "P"}</text>);
    } else if (tech === "slide" && nEv) {
      const dir = nextMidi >= myMidi ? 1 : -1; // up in pitch = up on the page
      out.push(<line x1={x1 + 8} y1={yMine + 3 * dir} x2={x2 - 6} y2={yNext - 3 * dir} stroke="var(--ink)" stroke-width={1.2} />);
    } else if (tech && typeof tech === "object") {
      const n = tech.bend;
      const label = ["", "½", "1", "1½", "2"][Math.max(1, Math.min(4, n))];
      const shape = ev.guitar?.bend;
      const pre = shape === "prebend" || shape === "prebendrelease";
      const xb = pre ? x1 + 9 : x1 + 17;
      const stroke = (d: string) => <path class="bend" d={d} fill="none" stroke="var(--ink)" stroke-width={1.1} />;
      // up: a curve after striking, a straight arrow when the string was already bent
      out.push(stroke(pre ? `M ${xb} ${yMine - 6} L ${xb} ${yMine - 12}` : `M ${x1 + 7} ${yMine - 2} C ${x1 + 14} ${yMine - 2}, ${xb} ${yMine - 5}, ${xb} ${yMine - 12}`));
      out.push(<path d={`M ${xb - 2.5} ${yMine - 10} L ${xb} ${yMine - 15} L ${xb + 2.5} ${yMine - 10} Z`} fill="var(--ink)" />);
      if (shape === "release" || shape === "prebendrelease") {
        const xr = xb + 11;
        out.push(stroke(`M ${xb} ${yMine - 15} C ${xr} ${yMine - 15}, ${xr} ${yMine - 12}, ${xr} ${yMine - 5}`));
        out.push(<path d={`M ${xr - 2.5} ${yMine - 7} L ${xr} ${yMine - 2} L ${xr + 2.5} ${yMine - 7} Z`} fill="var(--ink)" />);
      }
      out.push(<text x={xb} y={yMine - 18} text-anchor="middle" font-family="system-ui" font-size="9" fill="var(--ink)">{label}</text>);
    }
    // Lines over the tablature: each note draws its stretch, with the words where the passage starts.
    // (the event before may be in the measure before, on this system or on the one above)
    const before = k > 0 ? lane.events[k - 1].ev : (sys.measures.find((x) => x.index === m.index - 1)?.lanes.find(sameLane)?.events.slice(-1)[0]?.ev ?? prevLe?.ev ?? null);
    const top2 = lineY(1);
    const reach = nle && sameMeasure ? nle.x + 2 : m.x + m.width - 4;
    for (const [mark, words, name] of [["palm_mute", "P.M.", "palm-mute"], ["let_ring", "let ring", "let-ring"]] as const) {
      if (!ev.guitar?.[mark]) continue;
      // let ring goes above the palm mute only where there is one
      const dy = mark === "let_ring" && ev.guitar.palm_mute ? 19 : 8;
      const starts = !before?.guitar?.[mark];
      const goesOn = !!nEv?.guitar?.[mark] && !!nle;
      const from = starts ? le.x + (mark === "palm_mute" ? 22 : 36) : le.x - 2;
      const to = goesOn ? reach : Math.max(from, le.x + le.slotW - 6);
      out.push(
        <g class={name}>
          <Show when={starts}><text x={le.x} y={top2 - dy} font-family="serif" font-style="italic" font-size="10" fill="var(--ink)">{words}</text></Show>
          <line x1={from} x2={to} y1={top2 - dy - 3} y2={top2 - dy - 3} stroke="var(--ink)" stroke-width={0.9} stroke-dasharray="4 3" />
          <Show when={!goesOn}><line x1={to} x2={to} y1={top2 - dy - 7} y2={top2 - dy + 1} stroke="var(--ink)" stroke-width={0.9} /></Show>
        </g>,
      );
    }
    if (ev.guitar?.vibrato) {
      const waves = Math.max(2, Math.floor((le.slotW - 12) / 8));
      const lined = ev.guitar.palm_mute || ev.guitar.let_ring;
      const y = Math.min(yMine - (tech && typeof tech === "object" ? 28 : 9), top2 - (ev.guitar.palm_mute && ev.guitar.let_ring ? 33 : lined ? 24 : 5));
      out.push(<path class="vibrato" d={`M ${le.x + 2} ${y}` + ` q 2 -3.5 4 0 t 4 0`.repeat(waves)} fill="none" stroke="var(--ink)" stroke-width={1.2} />);
    }
    return out;
  };

  const tempoMarks = () => printedTempos(props.score);

  /** Line (or lines) closing measure `m` at `x`; a repeat sign takes the place of a special barline. */
  const barline = (x: number, y: number, h: number, m: number) => {
    const line = (at: number, width = 1, dash?: string) => <line x1={at} x2={at} y1={y} y2={y + h} stroke="var(--ink)" stroke-width={width} stroke-dasharray={dash} />;
    const kind = () => (props.score.parts[0].measures[m]?.end_repeat ? undefined : props.score.barlines?.find((b) => b.measure === m)?.kind);
    return (
      <g data-barline={kind() ?? "single"}>
        <Switch fallback={line(x)}>
          <Match when={kind() === "double"}>{line(x - 4)}{line(x)}</Match>
          <Match when={kind() === "final"}>{line(x - 5)}{line(x - 0.5, 3.5)}</Match>
          <Match when={kind() === "dashed"}>{line(x, 1, "5 4")}</Match>
          <Match when={kind() === "dotted"}>{line(x, 1.6, "1.5 3.5")}</Match>
        </Switch>
      </g>
    );
  };

  /** Tablature staff under a part with a tuning: one line per string, fret numbers on the lines. */
  const tabStaff = (pi: number, top: number, sys: LSystem) => {
    const part = props.score.parts[pi];
    const n = part.tuning!.length;
    // under the staff, or centred in the staff's place when the part shows only the tablature
    const ty = part.tab_only ? top + (STAFF_H - tabHeight(n)) / 2 : top + props.layout.tabDy;
    const x1 = sys.measures[0].x;
    const last = sys.measures[sys.measures.length - 1];
    const x2 = last.x + last.width;
    const lineY = (string: number) => ty + (string - 1) * TAB_SP;
    return (
      <g>
        <For each={Array.from({ length: n }, (_, i) => i)}>
          {(i) => <line x1={x1} x2={x2} y1={ty + i * TAB_SP} y2={ty + i * TAB_SP} stroke="var(--ink)" stroke-width={1} />}
        </For>
        <line x1={x1} x2={x1} y1={ty} y2={ty + tabHeight(n)} stroke="var(--ink)" stroke-width={1.4} />
        <For each={sys.measures}>
          {(m) => barline(m.x + m.width, ty, tabHeight(n), m.index)}
        </For>
        <text x={x1 + 8} y={ty + tabHeight(n) / 2 - 4} font-family="serif" font-weight="bold" font-size="12" fill="var(--ink)">T</text>
        <text x={x1 + 8} y={ty + tabHeight(n) / 2 + 8} font-family="serif" font-weight="bold" font-size="12" fill="var(--ink)">A</text>
        <text x={x1 + 8} y={ty + tabHeight(n) / 2 + 20} font-family="serif" font-weight="bold" font-size="12" fill="var(--ink)">B</text>
        <Show when={part.tab_only}>{tabRhythm(pi, top, ty, n, sys)}</Show>
        <Show when={props.fretLine && props.fretLine.part === pi}>
          <line x1={x1} x2={x2} y1={lineY(props.fretLine!.string)} y2={lineY(props.fretLine!.string)} stroke="var(--accent)" stroke-width={2.2} opacity={0.55} pointer-events="none" />
        </Show>
        <For each={sys.measures}>
          {(m) => (
            <For each={m.lanes.filter((l) => l.part === pi)}>
              {(lane) => {
                const positions = tabPositions(props.score, pi, lane.voice);
                return (
                  <For each={lane.events}>
                    {(le, ki) => {
                      const frets = positions.get(`${m.index}:${le.ev.start}`);
                      const ev = le.ev;
                      return (
                        <>
                        <Show when={frets && ev.kind === "note"}>{tabMarks(pi, lane, ki(), le, m, sys, lineY, positions)}</Show>
                        <Show when={frets && ev.kind === "note"}>
                          <For each={frets!}>
                            {(f, k) => {
                              const midi = ev.kind === "note" ? (ev.snd ?? ev.pitches.map(pitchMidi))[k()] : 0;
                              const x = le.x + 5;
                              const y = f ? lineY(f.string) : ty + tabHeight(n) / 2;
                              const label = ev.guitar?.dead ? "×" : !f ? "×" : ev.guitar?.harmonic ? `⟨${harmonicNode(f.fret)}⟩` : String(f.fret);
                              return (
                                <g style={props.onTabClick ? { cursor: "pointer" } : undefined} onClick={() => props.onTabClick?.(pi, lane.voice, m.index, ev.start, midi)}>
                                  <rect x={x - 1 - (label.length - 1) * 3} y={y - 5.5} width={5 + label.length * 5.2} height={11} fill="#fbfaf6" />
                                  <text x={x + 1.5} y={y + 4} text-anchor="middle" font-family="system-ui" font-size="11" fill="var(--ink)">{label}</text>
                                  <title>{f ? `Cuerda ${f.string}, traste ${f.fret}${ev.strings?.length ? " (fijada)" : ""}. Clic: otra cuerda` : "Fuera de la afinación"}</title>
                                </g>
                              );
                            }}
                          </For>
                        </Show>
                        </>
                      );
                    }}
                  </For>
                );
              }}
            </For>
          )}
        </For>
      </g>
    );
  };

  /** Key signature at `x`; with `prev` (a key change) the signs it cancels are drawn first as naturals. */
  const keySig = (top: number, x: number, clef: ClefKind, f: number, prev = 0) => {
    const posList = f > 0 ? CLEFS[clef].sharps : CLEFS[clef].flats;
    const nat = cancelledSigns(prev, f);
    const natFrom = Math.sign(prev) === Math.sign(f) ? Math.abs(f) : 0;
    const natPos = prev > 0 ? CLEFS[clef].sharps : CLEFS[clef].flats;
    const y = (list: readonly number[], i: number) => top + STAFF_H - list[i] * (SP / 2);
    return (
      <>
        <For each={Array.from({ length: nat }, (_, i) => i)}>
          {(j) => (
            <text x={x + j * 11} y={y(natPos, natFrom + j)} font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe261)}</text>
          )}
        </For>
        <For each={Array.from({ length: Math.abs(f) }, (_, i) => i)}>
          {(i) => (
            <text x={x + (nat + i) * 11} y={y(posList, i)} font-family="Bravura" font-size={FONT} fill="var(--ink)">
              {g(f > 0 ? 0xe262 : 0xe260)}
            </text>
          )}
        </For>
      </>
    );
  };

  /** Header and footer of one page, whose top is `y`. */
  const headerFooter = (page: number, pages: number, y: number, height: number) => {
    const set = () => props.score.header_footer!;
    const left = () => props.layout.left ?? 30;
    const right = () => props.layout.width - (props.layout.right ?? 30);
    const line = (kind: "header" | "footer", at: number) => (
      <For each={set()[kind]}>
        {(text, i) => {
          const words = () => expand(text, props.score, page, pages);
          return (
            <Show when={words()}>
              <text class={`page-${kind}`} x={[left(), props.layout.width / 2, right()][i()]} y={at} text-anchor={(["start", "middle", "end"] as const)[i()]} fill="var(--ink)" {...textAttrs(props.score, kind)}>{words()}</text>
            </Show>
          );
        }}
      </For>
    );
    return (
      <g>
        <Show when={page > 1 || set().header_first}>{line("header", y + 26)}</Show>
        <Show when={page > 1 || !set().no_footer_first}>{line("footer", y + height - 28)}</Show>
      </g>
    );
  };

  /** Where the text box of a system goes: above everything that stands over its first staff. */
  const frameTop = (sys: LSystem) => sys.top - 40 - sys.frame!.height;
  const frameBox = (sys: LSystem) => {
    const x = () => props.layout.left ?? 30;
    const width = () => props.layout.width - x() - (props.layout.right ?? 30);
    const font = () => fontOf(props.score, "frame");
    return (
      <g class="text-frame">
        <Show when={!props.printMode}>
          <rect x={x()} y={frameTop(sys)} width={width()} height={sys.frame!.height} fill="none" stroke="#c8c8c0" stroke-dasharray="4 4" />
        </Show>
        <For each={(sys.frame!.text ?? "").split("\n")}>
          {(text, i) => <text x={x() + 6} y={frameTop(sys) + font().size * (1.1 + 1.25 * i())} fill="var(--ink)" {...textAttrs(props.score, "frame")}>{text}</text>}
        </For>
      </g>
    );
  };

  /** A brace from `top` to `bottom`: the glyph is one staff high, so it is stretched. */
  const brace = (x: number, top: number, bottom: number) => <text class="brace" transform={`translate(${x} ${bottom}) scale(2.2 ${(bottom - top) / STAFF_H})`} font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe000)}</text>;

  return (
    <svg ref={svg} class="score" viewBox={`0 0 ${props.layout.width} ${props.layout.height}`} width={props.printMode ? String(props.layout.width) : "100%"} height={props.printMode ? String(props.layout.height) : undefined} role="img" aria-label={`Partitura${props.score.title ? `: ${props.score.title}` : ""}`}>
      {/* the sheets of the page view, with their numbers */}
      <For each={props.printMode ? [] : (props.layout.pages ?? [])}>
        {(page, n) => (
          <g class="sheet">
            <rect x={0} y={page.y} width={props.layout.width} height={page.height} fill="var(--paper)" />
            <Show when={props.score.header_footer} fallback={
              <Show when={props.layout.pages!.length > 1}>
                <text x={props.layout.width / 2} y={page.y + page.height - 30} text-anchor="middle" font-size="11" fill="var(--ink-dim)" font-family="system-ui">{`${props.score.title} — ${n() + 1}/${props.layout.pages!.length}`}</text>
              </Show>
            }>
              {headerFooter(n() + 1, props.layout.pages!.length, page.y, page.height)}
            </Show>
          </g>
        )}
      </For>
      <Show when={props.showTitle !== false}>
        <text class="score-title" onDblClick={() => props.onEditHeader?.()} x={props.layout.width / 2} y={(props.layout.top ?? 110) - 60} text-anchor="middle" fill="var(--ink)" {...textAttrs(props.score, "title")}>
          {props.score.title}
        </text>
        <Show when={props.score.subtitle}>
          <text class="score-subtitle" onDblClick={() => props.onEditHeader?.()} x={props.layout.width / 2} y={(props.layout.top ?? 110) - 38} text-anchor="middle" fill="var(--ink)" {...textAttrs(props.score, "subtitle")}>{props.score.subtitle}</text>
        </Show>
        <Show when={props.score.lyricist}>
          <text class="score-lyricist" onDblClick={() => props.onEditHeader?.()} x={(props.layout.left ?? 30) + 10} y={(props.layout.top ?? 110) - 32} fill="var(--ink-dim)" {...textAttrs(props.score, "lyricist")}>{props.score.lyricist}</text>
        </Show>
        <Show when={props.score.composer}>
          <text class="score-composer" onDblClick={() => props.onEditHeader?.()} x={props.layout.width - (props.layout.right ?? 30) - 10} y={(props.layout.top ?? 110) - 32} text-anchor="end" fill="var(--ink-dim)" {...textAttrs(props.score, "composer")}>{props.score.composer}</text>
        </Show>
      </Show>
      <Show when={props.pageNumber && props.score.header_footer}>
        {headerFooter(props.pageNumber![0], props.pageNumber![1], 0, props.layout.height)}
      </Show>
      <Show when={props.footer && !props.score.header_footer}>
        <text x={props.layout.width / 2} y={props.layout.height - 30} text-anchor="middle" font-size="11" fill="var(--ink-dim)" font-family="system-ui">{props.footer}</text>
      </Show>
      <For each={props.layout.systems}>
        {(sys) => (sys.hidden || !sys.frame ? null : frameBox(sys))}
      </For>
      <For each={props.layout.systems}>
        {(sys, index) => {
          if (sys.hidden) return null;
          const content = () => {
            const tops = props.layout.staffTops(sys);
            const first = sys.measures[0];
            const last = sys.measures[sys.measures.length - 1];
            return (
              <g>
                {/* the line that ties the staves of a system together */}
                <Show when={(props.layout.only ?? props.score.parts).length > 1}>
                  <line class="system-line" x1={first.x} x2={first.x} y1={tops[0]} y2={tops[tops.length - 1] + STAFF_H} stroke="var(--ink)" stroke-width={1} />
                </Show>
                <For each={instruments(props.score).filter((r) => r.length > 1 && !sys.off?.[r[0]])}>
                  {(r) => {
                    // brace over the staves of one instrument, outside the bracket of its family
                    const x = first.x - (families(props.score).some((f) => f.staves.includes(r[0])) ? 21 : 12);
                    return brace(x, tops[r[0]], tops[r[r.length - 1]] + STAFF_H);
                  }}
                </For>
                <For each={families(props.score).map((f) => ({ ...f, staves: f.staves.filter((i) => !sys.off?.[i]) })).filter((f) => f.staves.length > 1)}>
                  {(f) => {
                    const top = tops[f.staves[0]];
                    const bottom = tops[f.staves[f.staves.length - 1]] + STAFF_H;
                    if (f.group.kind === "brace") return brace(first.x - 12, top, bottom);
                    if (f.group.kind === "square") return <path class="group square" d={`M ${first.x} ${top} h -6 V ${bottom} h 6`} fill="none" stroke="var(--ink)" stroke-width={1.2} />;
                    return (
                      <g class="group bracket">
                        <rect x={first.x - 8} y={top - 1} width={4.5} height={bottom - top + 2} fill="var(--ink)" />
                        <text x={first.x - 8} y={top - 1} font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe003)}</text>
                        <text x={first.x - 8} y={bottom + 1} font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe004)}</text>
                      </g>
                    );
                  }}
                </For>
                <For each={props.score.parts}>
                  {(part, pi) => {
                    const top = tops[pi()];
                    // barlines run through the staves of one instrument
                    // and through those of a family that asks for it
                    const next = () => props.score.parts.findIndex((_, j) => j > pi() && !sys.off?.[j]);
                    const across = () => families(props.score).some((f) => f.group.barlines && f.staves.includes(pi()) && f.staves.includes(next()));
                    const lineH = () => (next() > 0 && (props.score.parts[next()].joined || across()) ? tops[next()] - top : STAFF_H);
                    if (sys.off?.[pi()]) return null;
                    return (
                      <g>
                        <Show when={!part.tab_only}>
                          <For each={[0, 1, 2, 3, 4]}>
                            {(l) => <line x1={first.x} x2={last.x + last.width} y1={top + l * SP} y2={top + l * SP} stroke="var(--ink)" stroke-width={1} />}
                          </For>
                          <text x={first.x + 6} y={top + (part.percussion ? 2 : CLEFS[clefAt(part, first.index, 0)].line) * SP} class="clef" font-family="Bravura" font-size={FONT} fill="var(--ink)">
                            {g(part.percussion ? 0xe069 : part.mensural ? MENSURAL_CLEF[clefAt(part, first.index, 0)] : CLEFS[clefAt(part, first.index, 0)].glyph)}
                          </text>
                        </Show>
                        <Show when={!part.joined && (sys === props.layout.systems[0] || (instruments(props.score).length > 1 && !props.layout.only)) && !part.instrument_changes?.some((c) => c.measure === first.index)}>
                          <text x={first.x + 4} y={top - 20} font-size="10" fill="var(--ink-dim)" font-family="system-ui" font-style="italic">{sys === props.layout.systems[0] ? partLabel(part, first.index) : changeAt(part, first.index)?.name ?? part.name}</text>
                        </Show>
                        <For each={part.joined ? [] : (part.instrument_changes ?? []).filter((c) => sys.measures.some((m) => m.index === c.measure))}>
                          {(c) => {
                            const m = sys.measures.find((x) => x.index === c.measure)!;
                            return <text class="instrument-change" x={m.x + (m.firstInSystem ? m.headerW : 0) + 6} y={top - 18} font-size="11" font-weight="600" fill="var(--ink)" font-family="system-ui">{c.name}</text>;
                          }}
                        </For>
                        <Show when={!part.percussion && !part.tab_only}>{keySig(top, first.x + 40, clefAt(part, first.index, 0), partKeyAt(props.score, part, first.index))}</Show>
                        <For each={sys.measures}>
                          {(m) => {
                            const lanes = m.lanes.filter((l) => l.part === pi());
                            // Hit areas: the active voice goes last so it wins when voices overlap.
                            const hitOrder = [...lanes].sort((a, b) => Number(a.voice === props.cursor.voice) - Number(b.voice === props.cursor.voice));
                            return (
                              <g>
                                <For each={part.tab_only ? [] : lanes}>
                                  {(own) => {
                                    const lane = crossLane(own, tops);
                                    const geo = computeBeams(lane, top, part.percussion, !!part.mensural);
                                    return (
                                      <g>
                                        <For each={lane.events}>{(le, k) => renderEvent(lane, le, k(), top, m, sys, geo)}</For>
                                        {tupletMarks(lane, top, geo)}
                                        <For each={geo.lines}>
                                          {(l) => <line x1={l.x1} y1={l.y1} x2={l.x2} y2={l.y2} stroke="var(--ink)" stroke-width={BEAM_T} />}
                                        </For>
                                      </g>
                                    );
                                  }}
                                </For>
                                <Show when={(m.restSpan ?? 0) > 1 && !part.tab_only}>
                                  {/* the cursor is somewhere inside the block */}
                                  <Show when={!props.printMode && props.cursor.part === pi() && props.cursor.m >= m.index && props.cursor.m < m.index + m.restSpan!}>
                                    <rect class="rest-cursor" x={m.x + (m.firstInSystem ? m.headerW : 0) + 4} y={top - 4} width={m.width - (m.firstInSystem ? m.headerW : 0) - 8} height={STAFF_H + 8} fill="var(--accent)" opacity={0.12} />
                                  </Show>
                                  <line x1={m.x + m.headerW + 8} x2={m.x + m.width - 8} y1={top + 2 * SP} y2={top + 2 * SP} stroke="var(--ink)" stroke-width={SP * 0.5} />
                                  <line x1={m.x + m.headerW + 8} x2={m.x + m.headerW + 8} y1={top + 1.2 * SP} y2={top + 2.8 * SP} stroke="var(--ink)" stroke-width={1.6} />
                                  <line x1={m.x + m.width - 8} x2={m.x + m.width - 8} y1={top + 1.2 * SP} y2={top + 2.8 * SP} stroke="var(--ink)" stroke-width={1.6} />
                                  <text x={m.x + (m.headerW + m.width) / 2} y={top - 6} text-anchor="middle" font-family="Georgia, serif" font-size="17" font-weight="600" fill="var(--ink)">{m.restSpan}</text>
                                </Show>
                                <Show when={m.showKey && !part.percussion && !part.tab_only && partKeyAt(props.score, part, m.index) !== partKeyAt(props.score, part, m.index - 1)}>
                                  {keySig(top, m.x + 6, clefAt(part, m.index, 0), partKeyAt(props.score, part, m.index), partKeyAt(props.score, part, m.index - 1))}
                                </Show>
                                <For each={m.clefs.filter((c) => c.part === pi())}>
                                  {(c) => (
                                    <text x={c.x + 2} y={top + CLEFS[c.clef].line * SP} class="clef clef-change" font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(part.mensural ? MENSURAL_CLEF[c.clef] : CLEFS[c.clef].small)}</text>
                                  )}
                                </For>
                                <Show when={m.showTime && part.mensural && mensuralTime(m.time.num, m.time.den) !== null}>
                                  <text x={m.x + m.headerW - 26} y={top + 2 * SP} font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(mensuralTime(m.time.num, m.time.den)!)}</text>
                                </Show>
                                <Show when={m.showTime && !(part.mensural && mensuralTime(m.time.num, m.time.den) !== null)}>
                                  <text x={m.x + m.headerW - 26} y={top + SP} font-family="Bravura" font-size={FONT} fill="var(--ink)">{timeDigits(m.time.num)}</text>
                                  <text x={m.x + m.headerW - 26} y={top + 3 * SP} font-family="Bravura" font-size={FONT} fill="var(--ink)">{timeDigits(m.time.den)}</text>
                                </Show>
                                <Show when={!part.tab_only && props.cursor.part === pi() && props.cursor.m === m.index && !lanes.some((l) => l.voice === props.cursor.voice)}>
                                  <rect x={m.x + m.headerW + 6} y={top - 6} width={16} height={STAFF_H + 12} rx={3} fill="var(--accent)" opacity={0.25} pointer-events="none" />
                                </Show>
                                <Show when={!props.printMode}>
                                  <For each={hitOrder}>{(lane) => <For each={lane.events}>{(le) => renderHit(lane, le, top, m)}</For>}</For>
                                </Show>
                                {(() => {
                                  const cur = props.score.parts[pi()].measures[m.index];
                                  const next = props.score.parts[pi()].measures[m.index + 1];
                                  const sameSystem = !!sys.measures.find((x) => x.index === m.index + 1);
                                  const endsHere = (cur?.end_repeat ?? 0) > 0;
                                  const startsNext = !!next?.start_repeat && sameSystem;
                                  const bx = m.x + m.width;
                                  const gy = top + STAFF_H;
                                  return (
                                    <g>
                                      <Show when={endsHere && startsNext}>
                                        <text x={bx} y={gy} text-anchor="middle" font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe042)}</text>
                                      </Show>
                                      <Show when={endsHere && !startsNext}>
                                        <text x={bx + 1} y={gy} text-anchor="end" font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe041)}</text>
                                      </Show>
                                      <Show when={pi() === 0 && ((cur?.markers?.length ?? 0) > 0 || cur?.jump)}>
                                        <For each={(cur?.markers ?? []).filter((k) => k === "Segno" || k === "Coda")}>
                                          {(k) => (
                                            <text class="sign" x={m.x + (m.firstInSystem ? m.headerW : 0) + 16} y={top - 12 + shift(keys.sign(m.index))} font-family="Bravura" font-size={String(SP * 2.4)} fill="var(--ink)">{g(k === "Segno" ? 0xe047 : 0xe048)}</text>
                                          )}
                                        </For>
                                        <text class="jump" x={bx - 4} y={top - 10 + shift(keys.jump(m.index))} text-anchor="end" font-size="12" font-style="italic" font-family="serif" fill="var(--ink)">
                                          {[...(cur?.markers ?? []).filter((k) => k === "ToCoda").map(() => "To Coda"), ...(cur?.markers ?? []).filter((k) => k === "Fine").map(() => "Fine"), ...(cur?.jump ? [JUMP_TEXT[cur.jump]] : [])].join("  ")}
                                        </text>
                                      </Show>
                                      <Show when={cur?.start_repeat && !(m.index > 0 && (props.score.parts[pi()].measures[m.index - 1]?.end_repeat ?? 0) > 0 && !m.firstInSystem)}>
                                        <text x={m.x + (m.firstInSystem ? m.headerW : 0) - 1} y={gy} font-family="Bravura" font-size={FONT} fill="var(--ink)">{g(0xe040)}</text>
                                      </Show>
                                    </g>
                                  );
                                })()}
                                {barline(m.x + m.width, top, lineH(), m.index)}
                                <Show when={m === last && m.index + (m.restSpan ?? 1) === props.score.parts[0].measures.length && !props.score.barlines?.some((b) => b.measure === m.index)}>
                                  <line x1={m.x + m.width + 4} x2={m.x + m.width + 4} y1={top} y2={top + lineH()} stroke="var(--ink)" stroke-width={3.5} />
                                </Show>
                              </g>
                            );
                          }}
                        </For>
                        <line x1={first.x} x2={first.x} y1={top} y2={top + STAFF_H} stroke="var(--ink)" stroke-width={1.4} />
                        <Show when={part.tuning && !part.percussion}>{tabStaff(pi(), top, sys)}</Show>
                      </g>
                    );
                  }}
                </For>
                <Show when={props.score.parts.length > 1}>
                  <line x1={first.x} x2={first.x} y1={tops[0]} y2={tops[tops.length - 1] + STAFF_H} stroke="var(--ink)" stroke-width={1.4} />
                </Show>
                <For each={(props.score.chords ?? []).filter((c) => sys.measures.some((m) => m.index === c.measure))}>
                  {(c) => {
                    const m = sys.measures.find((x) => x.index === c.measure)!;
                    const x = tickX(m, c.tick);
                    return (
                      <text class="chord-symbol" x={x - 2} y={tops[0] - 8 + shift(keys.chords(index()))} fill="var(--ink)" style={props.onChordClick ? { cursor: "pointer" } : undefined} onClick={(e) => props.onChordClick?.(c, e.clientX, e.clientY)} {...textAttrs(props.score, "chord")}>{chordName(c, keyAt(props.score, c.measure), transposeAt(props.score, props.score.parts[props.layout.only?.[0] ?? 0], c.measure))}<title>{c.manual ? "Fijado a mano (se conserva al actualizar)" : "Detectado (se recalcula al actualizar)"}</title></text>
                    );
                  }}
                </For>
                <For each={(props.score.diagrams ?? []).filter((d) => sys.measures.some((m) => m.index === d.measure))}>
                  {(d) => {
                    const m = sys.measures.find((x) => x.index === d.measure)!;
                    const n = d.frets.length;
                    const base = d.base ?? 1;
                    const gap = 6;
                    const fh = 7;
                    const w = (n - 1) * gap;
                    const left = tickX(m, d.tick) + 6 - w / 2;
                    const top = tops[0] - 34 - 4 * fh + shift(keys.chords(index()));
                    const covered = (s: number) => !!d.barre && s >= d.barre.from && s <= d.barre.to && d.frets[s] === d.barre.fret;
                    return (
                      <g class="fret-diagram" style={props.onDiagramClick ? { cursor: "pointer" } : undefined} onClick={(e) => props.onDiagramClick?.(d, e.clientX, e.clientY)} fill="var(--ink)" stroke="var(--ink)">
                        <For each={d.frets}>{(_, s) => <line x1={left + s() * gap} x2={left + s() * gap} y1={top} y2={top + 4 * fh} stroke-width={0.6} />}</For>
                        <For each={[0, 1, 2, 3, 4]}>{(r) => <line x1={left} x2={left + w} y1={top + r * fh} y2={top + r * fh} stroke-width={r === 0 && base === 1 ? 2 : 0.6} />}</For>
                        <For each={d.frets}>
                          {(f, s) => (
                            <>
                              <Show when={f < 0}><text x={left + s() * gap} y={top - 2.5} font-size="8" text-anchor="middle" stroke="none">×</text></Show>
                              <Show when={f === 0}><circle cx={left + s() * gap} cy={top - 4} r={1.9} fill="none" stroke-width={0.8} /></Show>
                              <Show when={f > 0 && !covered(s())}><circle cx={left + s() * gap} cy={top + (f - base + 0.5) * fh} r={2.5} stroke="none" /></Show>
                            </>
                          )}
                        </For>
                        <Show when={d.barre}>{(b) => <rect x={left + b().from * gap - 2.5} y={top + (b().fret - base + 0.5) * fh - 2.3} width={(b().to - b().from) * gap + 5} height={4.6} rx={2.3} stroke="none" />}</Show>
                        <Show when={base > 1}><text x={left - 3} y={top + fh * 0.5 + 3} font-size="8" text-anchor="end" stroke="none">{base}</text></Show>
                        <title>Diagrama de acorde (clic para cambiarlo)</title>
                      </g>
                    );
                  }}
                </For>
                <For each={tempoMarks().filter((c) => sys.measures.some((m) => m.index === c.measure))}>
                  {(c) => {
                    const m = sys.measures.find((x) => x.index === c.measure)!;
                    return (
                      <text class="tempo-mark" x={tempoX(props.score, m, c.tick)} y={tops[0] + headY(props.score) + shift(keys.head(c.measure))} font-size="13" font-weight="700" fill="var(--ink)" font-family="serif">
                        <tspan font-family="Bravura" font-size="15">{String.fromCodePoint(0xeca5)}</tspan> = {c.bpm}
                      </text>
                    );
                  }}
                </For>
                <For each={sys.measures}>
                  {(m) => {
                    const y = tops[0] + headY(props.score) + shift(keys.head(m.index));
                    const letter = () => props.score.parts[0]?.measures[m.index]?.rehearsal;
                    const texts = () => systemTexts(props.score, m);
                    const big = () => fontOf(props.score, "rehearsal", props.score.parts[0]?.measures[m.index]?.rehearsal_adjust).size / 14;
                    const mine = () => look(props.score.parts[0]?.measures[m.index]?.rehearsal_adjust, !!props.printMode);
                    return (
                      <>
                        <Show when={showsNumber(props.score.numbering, measureNumber(props.score, m.index) ?? 0, m.firstInSystem)}>
                          <text class="measure-number" x={m.x + m.headerW + 4} y={tops[0] - 22 + shift(keys.number(m.index))} font-size="10" fill="var(--ink-dim)" font-family="system-ui">{measureNumber(props.score, m.index)}</text>
                        </Show>
                        <Show when={letter()}>
                          <g class="rehearsal" transform={`translate(${mine().dx} ${mine().dy})`}>
                            <rect x={m.x} y={y + 5 - 20 * big()} width={rehearsalWidth(letter()!) * big()} height={20 * big()} fill="none" stroke={mine().ink} stroke-width={1.4} />
                            <text x={m.x + (rehearsalWidth(letter()!) * big()) / 2} y={y} text-anchor="middle" fill={mine().ink} {...textAttrs(props.score, "rehearsal", props.score.parts[0]?.measures[m.index]?.rehearsal_adjust)}>{letter()}</text>
                          </g>
                        </Show>
                        <Show when={!props.printMode && props.score.parts[0]?.measures[m.index]?.layout_break}>
                          {/* only on screen: where a break was put */}
                          <text class="layout-break" x={m.x + m.width} y={tops[0] - 20} text-anchor="end" font-size="15" fill="var(--accent)" font-family="system-ui">
                            {props.score.parts[0].measures[m.index].layout_break === "page" ? "⤓" : "↵"}
                          </text>
                        </Show>
                        <For each={texts()}>{(t) => <text class="system-text" x={t.x + (t.adjust?.x ?? 0)} y={y + (t.adjust?.y ?? 0)} fill={look(t.adjust, !!props.printMode).ink} {...textAttrs(props.score, "system", t.adjust)}>{t.text}</text>}</For>
                      </>
                    );
                  }}
                </For>
              </g>
            );
          };
          return <Show when={drawn(index())}>{untrack(content)}</Show>;
        }}
      </For>
      {/* notes written on another staff are picked where they are drawn */}
      <For each={props.layout.systems}>
        {(sys) => {
          if (sys.hidden) return null;
          const tops = props.layout.staffTops(sys);
          return sys.measures.flatMap((m) =>
            m.lanes.flatMap((lane) =>
              crossLane(lane, tops).events.filter((le) => le.cross && le.ev.kind === "note").map((le) => {
                const ev = le.ev as EventData & { kind: "note" };
                const ys = ev.pitches.map((p) => tops[lane.part] + STAFF_H + le.dy! - (staffIdx(false, p) - le.bottom) * (SP / 2));
                return (
                  <rect class="cross-hit" x={le.x - 2} y={Math.min(...ys) - 6} width={HEAD_W + 4} height={Math.max(...ys) - Math.min(...ys) + 12} fill="transparent" style={{ cursor: "pointer" }}
                    onMouseDown={(e) => props.onPick(lane.part, lane.voice, m.index, ev.start, null, e.shiftKey, e.ctrlKey || e.metaKey)} />
                );
              }),
            ),
          );
        }}
      </For>
      <For each={props.score.parts}>{(p, pi) => <For each={p.spanners ?? []}>{(sp) => renderSpanner(pi(), sp)}</For>}</For>
      <Show when={!props.printMode && props.onMark}>{markHits()}</Show>
    </svg>
  );
}
