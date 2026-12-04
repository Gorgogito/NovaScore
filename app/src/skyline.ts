// The room taken around a staff, as boxes. A mark asks for a place near where it likes to be and is moved away from
// the staff only as far as what is already there requires.

export interface Box {
  x1: number;
  x2: number;
  y1: number;
  y2: number;
}

/** Space left between two things. */
export const GAP = 2;

export class Skyline {
  private boxes: Box[] = [];

  add(x1: number, x2: number, y1: number, y2: number) {
    this.boxes.push({ x1: Math.min(x1, x2), x2: Math.max(x1, x2), y1: Math.min(y1, y2), y2: Math.max(y1, y2) });
  }

  /** The box in the way of this one, if any. */
  private hit(x1: number, x2: number, y1: number, y2: number): Box | undefined {
    return this.boxes.find((b) => b.x1 < x2 && b.x2 > x1 && b.y1 < y2 && b.y2 > y1);
  }

  /**
   * How far up a mark whose box is `x1..x2` by `y1..y2` has to go to be clear (zero or negative). It is not added.
   */
  pushUp(x1: number, x2: number, y1: number, y2: number): number {
    let shift = 0;
    for (let guard = 0; guard <= this.boxes.length; guard++) {
      const b = this.hit(x1, x2, y1 + shift, y2 + shift);
      if (!b) break;
      shift = b.y1 - GAP - y2;
    }
    return shift;
  }

  /** The same, downwards (zero or positive). */
  pushDown(x1: number, x2: number, y1: number, y2: number): number {
    let shift = 0;
    for (let guard = 0; guard <= this.boxes.length; guard++) {
      const b = this.hit(x1, x2, y1 + shift, y2 + shift);
      if (!b) break;
      shift = b.y2 + GAP - y1;
    }
    return shift;
  }

  /** How far below the origin of this skyline the origin of `lower` has to be for the two not to touch. */
  clearance(lower: Skyline, gap: number): number {
    let need = 0;
    for (const b of lower.boxes) for (const a of this.boxes) if (a.x1 < b.x2 && a.x2 > b.x1) need = Math.max(need, a.y2 - b.y1 + gap);
    return need;
  }

  /** Highest and lowest points taken (`fallback` when empty). */
  extent(fallbackTop: number, fallbackBottom: number): [number, number] {
    return [this.boxes.reduce((a, b) => Math.min(a, b.y1), fallbackTop), this.boxes.reduce((a, b) => Math.max(a, b.y2), fallbackBottom)];
  }
}

/** A mark that wants to share its height with others: its box where it likes to be. */
export type Wanted = Box & { key: string };

/**
 * Place a row of marks that look better aligned: all move by what the most crowded one needs. Returns the shift and
 * takes their room.
 */
export function placeRow(sky: Skyline, row: Wanted[], direction: "up" | "down"): number {
  const shift = row.reduce((a, w) => (direction === "up" ? Math.min(a, sky.pushUp(w.x1, w.x2, w.y1, w.y2)) : Math.max(a, sky.pushDown(w.x1, w.x2, w.y1, w.y2))), 0);
  for (const w of row) sky.add(w.x1, w.x2, w.y1 + shift, w.y2 + shift);
  return shift;
}
