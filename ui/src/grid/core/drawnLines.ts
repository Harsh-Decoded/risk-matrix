// Which lines are drawn while the list scrolls. The scroll's own frame draws only what its window shows and is not there
// yet, so the frame stays short however far the list moved; the spare lines beyond the window are drawn once that frame
// is on screen (a background draw that the next scroll may interrupt), so a line is ready before it scrolls in.

/** The first and the last line of a stretch, both included (none: the last before the first). */
export type LineSpan = { first: number; last: number }

/** Spare lines beyond each side of the window: more than a wheel notch, or a frame of a fast flick, moves. */
export const SPARE_LINES = 10

/**
 * The lines to draw for the window `win` while `rested` is the window of the last background draw: the window's own, and
 * the ones that draw left around it as long as they are near. A jump far away starts with the window alone.
 */
export function drawnLines(win: LineSpan, rested: LineSpan, count: number, spare = SPARE_LINES): LineSpan {
  if (win.last < win.first) return win
  const there = { first: rested.first - spare, last: rested.last + spare }
  if (there.first > win.last + 1 || there.last < win.first - 1) return win
  return {
    first: Math.max(0, Math.min(win.first, Math.max(there.first, win.first - 2 * spare))),
    last: Math.min(count - 1, Math.max(win.last, Math.min(there.last, win.last + 2 * spare))),
  }
}
