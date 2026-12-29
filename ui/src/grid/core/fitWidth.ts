// The width a column needs so nothing in it is cut: the widest of its caption, its totals cells and its lines. The lines
// out of view count too; `drawn` is the widest of those in view as they are really drawn (a page's own cells may hold
// more than their text).

/**
 * How wide a text is in the grid: a caption (with all its header cell holds, or alone), a cell's text, a totals cell's;
 * and what a cell holds beside its text.
 */
export type TextFit = {
  caption: (text: string) => number
  /** a caption's words alone */
  head: (text: string) => number
  cell: (text: string, figure: boolean) => number
  total: (text: string, figure: boolean) => number
  /** px a cell holds beside its text (`cellRoom`) */
  room: number
}

/**
 * rem a header cell holds beside its caption: its left padding, its right one (the funnel and the menu button stand in
 * it) and the gap before the sort mark (look.ts HEAD_CELL and HEAD_BUTTON, HeaderLane's `pr-9`)
 */
const HEAD_ROOM_REM = 0.375 + 2.25 + 0.25
/** rem of a cell's paddings, left and right (look.ts CELL) */
const CELL_PADDING_REM = 0.75

/**
 * px a header cell holds beside its caption when the root's font size is `rem` px (the UI scale sets it): its paddings
 * and the gap, which follow the scale, the sort mark `sortMark` px wide, which follows the text size, its 1 px rule and
 * 1 to spare.
 */
export const captionRoom = (rem: number, sortMark: number): number => HEAD_ROOM_REM * rem + sortMark + 2

/** px a cell holds beside its text when the root's font size is `rem` px: its paddings, its rule (2 at the last pinned column) and 2 to spare. */
export const cellRoom = (rem: number): number => Math.ceil(CELL_PADDING_REM * rem) + 4

export type FitInput = {
  caption: string
  /** drawn in the figure face */
  figure: boolean
  /** every line's text, and the px drawn before it (a step, a triangle) */
  lines: Iterable<{ text: string; before?: number }>
  /** every totals cell: its figure with the word before it (Avg, Max), or the totals line's label */
  totals: Iterable<{ text: string; word?: string; label?: boolean }>
  /** the widest of the cells in view, as drawn */
  drawn: number
  /** its figures change while you look: room for one more digit, so the next change is not cut */
  changing: boolean
}

export function fitWidth(x: FitInput, m: TextFit): number {
  const { figure } = x
  let w = x.drawn
  // figures are as wide as they are long, so only the longest is measured; words are measured once each
  let longest = ''
  const words = new Map<string, number>()
  for (const { text, before = 0 } of x.lines) {
    if (figure && !before) {
      if (text.length > longest.length) longest = text
    } else if ((words.get(text) ?? -1) < before) words.set(text, before)
  }
  if (longest) w = Math.max(w, m.cell(longest, true) + m.room)
  for (const [text, before] of words) w = Math.max(w, before + m.cell(text, figure) + m.room)
  for (const t of x.totals) w = Math.max(w, (t.word ? m.cell(`${t.word} `, false) : 0) + m.total(t.text, figure && !t.label) + m.room)
  if (x.changing && w > 0) w += m.cell('0,', true)
  return Math.max(m.caption(x.caption), Math.ceil(w))
}
