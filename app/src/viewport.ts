// Which systems of a laid-out score have to be drawn: only those near what the screen shows. Drawing every system of
// a long score costs hundreds of thousands of SVG nodes, and they are rebuilt on every edit.

/** Room above a system for chord symbols, tempo marks and endings drawn over its first staff. */
const ABOVE = 90;

/**
 * Indices `[first, last]` of the systems that touch the band `y0..y1` (layout units); `tops` are the systems' tops in
 * order and `height` the end of the last one. A band outside the score gives the nearest system.
 */
export function systemsInBand(tops: number[], height: number, y0: number, y1: number): [number, number] {
  if (!tops.length) return [0, -1];
  const startOf = (i: number) => tops[i] - ABOVE;
  const endOf = (i: number) => (i + 1 < tops.length ? tops[i + 1] : height);
  let first = 0;
  while (first + 1 < tops.length && endOf(first) < y0) first++;
  let last = first;
  while (last + 1 < tops.length && startOf(last + 1) <= y1) last++;
  return [first, last];
}
