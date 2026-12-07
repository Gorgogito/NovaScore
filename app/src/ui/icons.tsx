/** What each command shows on a button of the toolbars and palettes: music symbols as MuseScore does. */
import { For, JSX } from "solid-js";
import { ARTIC_GLYPH, dynamicText, FLAT_POS, ORNAMENT_GLYPH, BREATH_GLYPH, FERMATA_GLYPH, SHARP_POS } from "../glyphs";

const g = (code: number) => String.fromCodePoint(code);
const Svg = (props: { w?: number; h?: number; children: JSX.Element }) => (
  <svg class="icon" width={props.w ?? 30} height={props.h ?? 28} viewBox={`0 0 ${props.w ?? 30} ${props.h ?? 28}`} aria-hidden="true">{props.children}</svg>
);
const Glyph = (props: { code: number | string; x?: number; y: number; size?: number }) => (
  <text x={props.x ?? 15} y={props.y} font-family="Bravura" font-size={String(props.size ?? 24)} text-anchor="middle" fill="currentColor">
    {typeof props.code === "number" ? g(props.code) : props.code}
  </text>
);
const one = (code: number, y: number, size?: number, w?: number) => () => <Svg w={w}><Glyph code={code} x={(w ?? 30) / 2} y={y} size={size} /></Svg>;
const path = (d: string, extra?: JSX.Element, w = 36) => () => (
  <Svg w={w}><path d={d} fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />{extra}</Svg>
);
const word = (text: string, italic = false) => () => <span class="icon-word" classList={{ italic }}>{text}</span>;

const staff = (w: number) => <For each={[0, 1, 2, 3, 4]}>{(i) => <line x1="1" x2={w - 1} y1={8 + i * 4} y2={8 + i * 4} stroke="currentColor" stroke-width="0.6" opacity="0.55" />}</For>;

/** A short staff in treble position with the accidentals of a key signature. */
const keyIcon = (fifths: number) => () => (
  <Svg w={56} h={32}>
    {staff(56)}
    <For each={Array.from({ length: Math.abs(fifths) }, (_, i) => i)}>
      {(i) => <Glyph code={fifths > 0 ? 0xe262 : 0xe260} x={8 + i * 6.5} y={24 - (fifths > 0 ? SHARP_POS : FLAT_POS)[i] * 2} size={16} />}
    </For>
  </Svg>
);

const digits = (n: number) => [...String(n)].map((d) => g(0xe080 + Number(d))).join("");
const timeIcon = (num: number, den: number) => () => (
  <Svg w={32} h={36}>
    <Glyph code={digits(num)} x={16} y={11} size={20} />
    <Glyph code={digits(den)} x={16} y={27} size={20} />
  </Svg>
);

const clefIcon = (code: number, line: number) => () => (
  <Svg w={34} h={36}>
    <For each={[0, 1, 2, 3, 4]}>{(i) => <line x1="2" x2="32" y1={10 + i * 4} y2={10 + i * 4} stroke="currentColor" stroke-width="0.6" opacity="0.55" />}</For>
    <Glyph code={code} x={16} y={line} size={16} />
  </Svg>
);

const dot = (x: number, y: number) => <ellipse cx={x} cy={y} rx="3.4" ry="2.6" fill="currentColor" />;
const ottava = (code: number) => () => (
  <Svg w={44}>
    <Glyph code={code} x={13} y={19} size={18} />
    <path d="M 26 12 L 40 12 L 40 19" fill="none" stroke="currentColor" stroke-width="1.2" stroke-dasharray="3 2" />
  </Svg>
);
const repeat = (code: number) => () => <Svg><Glyph code={code} y={24} size={20} /></Svg>;
const ending = (n: number) => () => (
  <Svg w={34}>
    <path d="M 5 22 L 5 7 L 30 7" fill="none" stroke="currentColor" stroke-width="1.3" />
    <text x="9" y="19" font-size="11" fill="currentColor">{n}.</text>
  </Svg>
);

const FIXED: Record<string, () => JSX.Element> = {
  "note.input": path("M 11 22 L 12.5 17 L 23 6.5 L 26.5 10 L 16 20.5 Z M 20.5 9 L 24 12.5"),
  "note.duration.1": one(0xe1df, 25, 21),
  "note.duration.2": one(0xe1db, 24, 21),
  "note.duration.3": one(0xe1d9, 23, 22),
  "note.duration.4": one(0xe1d7, 23, 22),
  "note.duration.5": one(0xe1d5, 23, 22),
  "note.duration.6": one(0xe1d3, 23, 22),
  "note.duration.7": one(0xe1d2, 17, 22),
  "note.duration.8": one(0xe1d0, 17, 22),
  "note.dot": () => <Svg><Glyph code={0xe1d5} x={11} y={23} size={22} /><circle cx="20" cy="21" r="2.2" fill="currentColor" /></Svg>,
  "note.doubleDot": () => <Svg><Glyph code={0xe1d5} x={9} y={23} size={22} /><circle cx="18" cy="21" r="2" fill="currentColor" /><circle cx="24" cy="21" r="2" fill="currentColor" /></Svg>,
  "note.rest": one(0xe4e5, 14, 24),
  "note.doubleFlat": one(0xe264, 18),
  "note.flat": one(0xe260, 18),
  "note.natural": one(0xe261, 14),
  "note.sharp": one(0xe262, 14),
  "note.doubleSharp": one(0xe263, 14),
  "note.tie": path("M 9 11 Q 18 3 27 11", <>{dot(8, 17)}{dot(28, 17)}</>),
  "mark.slur": path("M 7 15 Q 18 1 30 9", <>{dot(8, 21)}{dot(28, 15)}</>),
  "mark.crescendo": path("M 31 7 L 5 14 L 31 21"),
  "mark.decrescendo": path("M 5 7 L 31 14 L 5 21"),
  "mark.remove": path("M 7 18 Q 18 4 29 18 M 12 10 L 24 22 M 24 10 L 12 22"),
  "barline.double": path("M 15 4 L 15 24 M 20 4 L 20 24"),
  "barline.final": path("M 14 4 L 14 24", <path d="M 20 4 L 20 24" stroke="currentColor" stroke-width="4" />),
  "barline.dashed": () => <Svg w={36}><path d="M 18 4 L 18 24" stroke="currentColor" stroke-width="1.6" stroke-dasharray="5 3" /></Svg>,
  "barline.dotted": () => <Svg w={36}><path d="M 18 5 L 18 24" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-dasharray="0.1 4.5" /></Svg>,
  "mark.repeatStart": repeat(0xe040),
  "mark.repeatEnd": repeat(0xe041),
  "mark.volta1": ending(1),
  "mark.volta2": ending(2),
  "mark.segno": one(0xe047, 22, 20),
  "mark.coda": one(0xe048, 20, 20),
  "mark.toCoda": word("To Coda", true),
  "mark.fine": word("Fine", true),
  "mark.line.ottava8va": ottava(0xe511),
  "mark.line.ottava8vb": ottava(0xe512),
  "mark.line.ottava15ma": ottava(0xe515),
  "mark.line.ottava15mb": ottava(0xe516),
  "mark.line.pedal": one(0xe650, 20, 20, 36),
  "mark.line.trill": one(0xe566, 20, 22),
  "text.staff": word("Texto", true),
  "text.lyrics": word("Letra"),
  "text.chord": word("C7"),
  "text.diagram": word("▦"),
  "text.fingering": word("1·3"),
  "text.figured": word("⁶₄"),
  "text.system": word("Sistema"),
  "text.expression": word("dolce", true),
  "text.rehearsal": word("[A]"),
  "mark.line.ritardando": word("rit.", true),
  "mark.line.accelerando": word("accel.", true),
  "clef.set.treble": clefIcon(0xe050, 22),
  "clef.set.bass": clefIcon(0xe062, 14),
  "clef.set.alto": clefIcon(0xe05c, 18),
  "clef.set.tenor": clefIcon(0xe05c, 14),
};

const FX_ICON: Record<string, number> = { arpeggio: 0xe634, arpeggioup: 0xe635, arpeggiodown: 0xe636, tremolo1: 0xe220, tremolo2: 0xe221, tremolo3: 0xe222 };
const GRACE_ICON: Record<string, number> = { acciaccatura: 0xe560, appoggiatura: 0xe562, grace4: 0xe1d5, grace16: 0xe1d9, grace32: 0xe1db };

/** The symbol of a command, or `null` when it is better shown with its name. */
export function commandIcon(id: string): JSX.Element | null {
  const fixed = FIXED[id];
  if (fixed) return fixed();
  const [group, kind, value] = id.split(".");
  if (group === "mark" && kind === "dynamic") return <Svg w={40}><Glyph code={dynamicText(value)} x={20} y={19} size={value.length > 2 ? 24 : 29} /></Svg>;
  if (group === "mark" && kind === "artic") {
    const code = ARTIC_GLYPH[value]?.[0] ?? ORNAMENT_GLYPH[value];
    return code ? <Svg><Glyph code={code} y={ORNAMENT_GLYPH[value] ? 18 : 16} size={ORNAMENT_GLYPH[value] ? 22 : 30} /></Svg> : null;
  }
  if (group === "fx" && FX_ICON[kind]) return <Svg><Glyph code={FX_ICON[kind]} y={18} size={22} /></Svg>;
  if (group === "grace" && GRACE_ICON[kind]) return <Svg><Glyph code={GRACE_ICON[kind]} y={20} size={24} /></Svg>;
  if (group === "mark" && kind === "hold") {
    const code = value === "comma" || value === "caesura" ? BREATH_GLYPH[value] : FERMATA_GLYPH[value === "angled" ? "short" : value === "square" ? "long" : "normal"][0];
    return <Svg><Glyph code={code} y={value === "caesura" ? 22 : value === "comma" ? 20 : 18} size={26} /></Svg>;
  }
  if (group === "key" && kind === "set") return keyIcon(Number(value))();
  if (group === "time" && kind === "set") {
    const [num, den] = value.split("/").map(Number);
    return timeIcon(num, den)();
  }
  return null;
}
