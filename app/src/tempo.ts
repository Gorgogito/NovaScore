/** Playing time with tempo changes: `[tick, quarter notes per minute]` wherever it changes, the first at tick 0. */
export type TempoMap = [tick: number, bpm: number][];

/** Seconds from the start of the piece to a tick of playing time. */
export function clock(map: TempoMap, ppq = 480): (tick: number) => number {
  const points: { tick: number; at: number; spt: number }[] = [];
  let at = 0;
  for (const [tick, bpm] of map.length ? map : ([[0, 100]] as TempoMap)) {
    const prev = points[points.length - 1];
    if (prev) at += (tick - prev.tick) * prev.spt;
    points.push({ tick, at, spt: 60 / (bpm * ppq) });
  }
  return (tick) => {
    let lo = 0;
    let hi = points.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (points[mid].tick <= tick) lo = mid;
      else hi = mid - 1;
    }
    const p = points[lo];
    return p.at + (tick - p.tick) * p.spt;
  };
}
