// Line heights that follow the Appearance text size and UI scale. The row sizes (S 22, M 28, L 34 px) were drawn for
// 12 px text at 100 %, so a larger text size or scale makes every line taller by the same factor and the text stays in
// the middle of its line. A header line holds one line of captions (each column is as wide as its caption). A phone's
// lines are measured from the text they hold instead.
import type { BandItem } from './bands'

/** The text size the row sizes were drawn for, in px. */
const BASE_TEXT_PX = 12
/** px a header line has over a data line (one line of captions) */
const HEAD_EXTRA = 6
/** a header caption's size against the cells' text: a little smaller (look.ts CAPTION says the same in em) */
export const HEAD_TEXT = 0.9

/** A line's height: the row size's height for 12 px text, grown (or eased down) with the cells' text size in px. */
export function lineHeightFor(base: number, textPx: number): number {
  const f = textPx > 0 ? Math.max(0.85, textPx / BASE_TEXT_PX) : 1
  return Math.max(16, Math.round(base * f))
}

/** The header line: a data line's height and a little more. */
export const headHeightFor = (rowH: number): number => rowH + HEAD_EXTRA

/**
 * The heights of the grid's lines: the header of any table, a sub-table's title, a totals line, the totals of a single
 * row, and the rows of each table. A height of 0 = no such line.
 */
export type LineSizes = { head: number; title: number; foot: number; loneFoot: number; rows: readonly number[] }

/** A wide screen: every line as tall as a row, the headers a little taller. */
export const wideSizes = (rowH: number, tables: number): LineSizes => ({
  head: headHeightFor(rowH),
  title: rowH,
  foot: rowH,
  loneFoot: rowH,
  rows: Array.from({ length: tables }, () => rowH),
})

/** px above and below a line's text on a phone, and the least height a finger finds */
const TOUCH_PAD = 4
const TOUCH_LEAST = 36
const phoneLine = (textPx: number, lines: number) => Math.max(TOUCH_LEAST, lines * Math.ceil(textPx * 1.25) + 2 * TOUCH_PAD)

/**
 * A phone, with `tables` tables: captions on two lines, and a row of any table two lines of text (a name with what else
 * it is called under it, or words that wrap; each pinned column has a cell of its own) and a finger need. A sub-table
 * stands right under the row that opened it, so its title takes no line; the totals of a single row would only repeat it.
 */
export const phoneSizes = (textPx: number, tables: number): LineSizes => ({
  head: phoneLine(textPx * HEAD_TEXT, 2),
  title: 0,
  foot: phoneLine(textPx, 2),
  loneFoot: 0,
  rows: Array.from({ length: tables }, () => phoneLine(textPx, 2)),
})

/** The height of a sub-table's own line (its title or totals), without the gap a box has beside it. */
export const bandLineHeight = (it: BandItem<unknown>, s: LineSizes): number => (it.kind === 'title' ? s.title : it.kind === 'foot' ? (it.rows.length < 2 ? s.loneFoot : s.foot) : 0)

/** Each line's height; `gap` = px above a boxed sub-table and below it. */
export const lineHeights = (items: readonly BandItem<unknown>[], s: LineSizes, gap: number): number[] =>
  items.map((it) => (it.kind === 'head' ? s.head : it.kind === 'row' ? (s.rows[it.table] ?? s.foot) : bandLineHeight(it, s) + gap))
