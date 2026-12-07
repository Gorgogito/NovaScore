/** SMuFL code points (Bravura) and positions shared by the score drawing and the palette icons. */
export const ACC_GLYPH: Record<number, number> = { [-2]: 0xe264, [-1]: 0xe260, 0: 0xe261, 1: 0xe262, 2: 0xe263 };
export const SHARP_POS = [8, 5, 9, 6, 3, 7, 4];
export const FLAT_POS = [4, 7, 3, 6, 2, 5, 1];

/** Per clef: where the key signature goes (staff positions from the bottom line) and its symbols. `line` is the
 *  staff space (from the top) where the glyph sits; `small` is the symbol used for a change inside the piece. */
export const CLEFS = {
  treble: { glyph: 0xe050, small: 0xe07a, line: 3, sharps: SHARP_POS, flats: FLAT_POS },
  bass: { glyph: 0xe062, small: 0xe07c, line: 1, sharps: SHARP_POS.map((p) => p - 2), flats: FLAT_POS.map((p) => p - 2) },
  alto: { glyph: 0xe05c, small: 0xe07b, line: 2, sharps: SHARP_POS.map((p) => p - 1), flats: FLAT_POS.map((p) => p - 1) },
  // the tenor sharps do not follow the pattern of the other clefs
  tenor: { glyph: 0xe05c, small: 0xe07b, line: 1, sharps: [2, 6, 3, 7, 4, 8, 5], flats: FLAT_POS.map((p) => p + 1) },
} as const;
/** White mensural notation (Bravura): a note head for each length, from the modern duration it stands for
 *  (breve = brevis, whole = semibrevis, half = minima, quarter and shorter = semiminima and below). The stems
 *  and flags are the ones the modern note already gets. */
export const mensuralHead = (base: number) => (base >= 3840 ? 0xe935 : base >= 1920 ? 0xe939 : base >= 960 ? 0xe939 : 0xe938);
/** Mensural clefs: G, F and C (the C one stands for alto and tenor). */
export const MENSURAL_CLEF = { treble: 0xe900, bass: 0xe903, alto: 0xe906, tenor: 0xe906 } as const;
/** Time signatures as prolation signs, when there is one for them: C, cut C, O, C with a dot, O with a dot. */
export function mensuralTime(num: number, den: number): number | null {
  if (num === 4 && den === 4) return 0xe915;
  if (num === 2 && den === 2) return 0xe917;
  if (num === 3 && (den === 2 || den === 4 || den === 8)) return 0xe911;
  if (num === 6 && (den === 4 || den === 8)) return 0xe914;
  if (num === 9 && (den === 4 || den === 8)) return 0xe910;
  return null;
}
// SMuFL dynamics are built from single letters: p m f r s z.
const DYN_GLYPH: Record<string, number> = { p: 0xe520, m: 0xe521, f: 0xe522, r: 0xe523, s: 0xe524, z: 0xe525 };
export const dynamicText = (name: string) => [...name].map((c) => String.fromCodePoint(DYN_GLYPH[c] ?? 0x20)).join("");
// Articulation glyphs: [above, below].
export const ARTIC_GLYPH: Record<string, [number, number]> = {
  staccato: [0xe4a2, 0xe4a3],
  staccatissimo: [0xe4a6, 0xe4a7],
  tenuto: [0xe4a4, 0xe4a5],
  accent: [0xe4a0, 0xe4a1],
  marcato: [0xe4ac, 0xe4ad],
  portato: [0xe4b2, 0xe4b3],
};
// Fermatas: [above, below]; breath marks.
export const FERMATA_GLYPH = { normal: [0xe4c0, 0xe4c1], short: [0xe4c4, 0xe4c5], long: [0xe4c6, 0xe4c7] } as const;
export const BREATH_GLYPH = { comma: 0xe4ce, caesura: 0xe4d1 } as const;
// Ornaments are always drawn above the staff.
export const ORNAMENT_GLYPH: Record<string, number> = { mordent: 0xe56d, shorttrill: 0xe56c, turn: 0xe567, invertedturn: 0xe568 };
