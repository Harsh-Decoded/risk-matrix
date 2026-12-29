// How wide a table's columns are on a phone: as narrow as what they show allows, whatever the layout says for a wide
// screen. Captions and names take two lines, figures one that is never cut. A width only grows while the table keeps
// its columns, so they do not move with every tick. A column that shows nothing on any line has no width: it is left
// out until it has something to show.
import type { Unit } from './numberFormat'

/** Text widths at the sizes the table draws with now. */
export type PhoneMeasure = {
  cell: (text: string, figure: boolean) => number
  total: (text: string, figure: boolean) => number
  head: (text: string) => number
}

/** px a cell holds beside its text: 6 at each side, its rule, 1 to spare */
const CELL_ROOM = 14
/** px between a cell's own text and each column drawn inside it (the cell's gap) */
const JOINED_GAP = 8
/** px a mark takes beside a caption: the sort arrow, the dot of a filtered column */
const MARK_ROOM = 12
/** px before a name: the triangle of a line that opens, the "!" of a marked one */
export const TRIANGLE_ROOM = 14
export const MARKED_ROOM = 8
/** the widest a column of words gets, in text heights: more goes to the second line, then an ellipsis */
const WORDS_MAX = 11
/**
 * the column that names a line (a table's first) in text heights: its least ("Total, 13 rows" on two lines), its most (a
 * contract on two lines whole, down to its strike), and the most a second line that may be cut asks for
 */
const NAME_MIN = 4.5
const NAME_MAX = 11.5
const MORE_MAX = 6.5

/** The width of words on two lines: the break between two words that leaves the longer line shortest. */
export function twoLines(text: string, width: (s: string) => number): number {
  const words = text.split(' ').filter(Boolean)
  let best = width(text)
  for (let i = 1; i < words.length; i++) best = Math.min(best, Math.max(width(words.slice(0, i).join(' ')), width(words.slice(i).join(' '))))
  return best
}

/** A caption on two lines, with its marks beside it. */
export const captionWidth = (caption: string, marks: number, m: PhoneMeasure): number => twoLines(caption, m.head) + marks * MARK_ROOM

/** A cell's words on two lines, up to the widest a column of words gets. */
export const wordsWidth = (text: string, textPx: number, m: PhoneMeasure): number => Math.min(WORDS_MAX * textPx, twoLines(text, (s) => m.cell(s, false)))

/**
 * A figure's cell with columns drawn inside it: its own text, then each of theirs after a gap, all on its one line in the
 * figures' face (the cell's face, whatever kind the joined columns are).
 */
export const joinedWidth = (texts: readonly string[], m: PhoneMeasure): number => texts.reduce((px, s, i) => px + (i ? JOINED_GAP : 0) + m.cell(s, true), 0)

/**
 * What the cell that names a line asks for, up to its column's share of the screen. A name alone takes two lines; what
 * else it is called (a name joined to a client's code) goes on the second line and asks for a little: it is cut rather
 * than taking the figures' room.
 */
export function nameWidth(name: string, more: string, textPx: number, m: PhoneMeasure): number {
  const text = (s: string) => m.cell(s, false)
  return Math.min(NAME_MAX * textPx, more ? Math.max(text(name), Math.min(MORE_MAX * textPx, text(more))) : twoLines(name, text))
}

/** The column that names a line: the widest of its names (with what stands before them) and its caption. */
export const nameColumnWidth = (names: number, caption: number, textPx: number): number => Math.ceil(Math.max(NAME_MIN * textPx, names, Math.min(NAME_MAX * textPx, caption)) + CELL_ROOM)

/** The steps of short money: rupees below a thousand, then thousands, then lakhs (crores go on without an end). */
const SHORT_STEPS = [
  [1, 1e3],
  [1e3, 1e5],
  [1e5, 1e7],
] as const

/** The figures that can read widest between a column's smallest and largest, at the decimals it shows. */
export function widestFigures(min: number, max: number, unit: Unit, decimals = 2): number[] {
  // the widest of each short step: 99.99 of a unit is wider than 1.00 of the next one up (99 and 1 at no decimals)
  const shortEnds = SHORT_STEPS.map(([size, next]) => next - size * 10 ** -decimals)
  const ends = unit === 'short' ? shortEnds.flatMap((x) => [...(x < max ? [x] : []), ...(-x > min ? [-x] : [])]) : []
  return [min, max, ...ends]
}

/** A column's width from the widest of its caption, its cells and its totals. */
export function columnWidth(
  c: {
    caption: number
    cells: number
    totals: number
    /** its figures change while you look: room for a digit or a minus more, so the columns seldom move */
    changing: boolean
    /** the page draws the cell itself and may put a mark beside the text */
    drawn: boolean
  },
  textPx: number,
  m: PhoneMeasure,
): number {
  const body = Math.max(c.cells, c.totals) + (c.changing ? m.cell('0', true) : 0) + (c.drawn ? textPx : 0)
  return Math.ceil(Math.max(c.caption, body) + CELL_ROOM)
}

export type Widths = ReadonlyMap<string, number>

/** The widths a table had, grown to what it needs now (the same object when nothing grew). */
export function grown(had: Widths, need: Widths): Widths {
  let out: Map<string, number> | null = null
  for (const [id, w] of need) if (w > (had.get(id) ?? 0)) (out ??= new Map(had)).set(id, w)
  return out ?? had
}

/** A table's widths, with the columns and the measures they were found for. */
export type KnownWidths<C> = { of: readonly C[]; by: PhoneMeasure; widths: Widths }

/**
 * A table's columns at the widths found for them, or at the width the layout gives one (a column dragged wider or
 * narrower, on either screen). One that has shown nothing yet is left out (a pinned one too); the first, which names the
 * line, and the page's own action columns always stand.
 */
export function atWidths<C extends { id: string; width: number; locked: unknown }>(candidates: readonly C[], known: KnownWidths<C> | undefined, set?: ReadonlyMap<string, number>): C[] {
  const widths = known?.of === candidates ? known.widths : undefined
  return candidates.flatMap((c, i) => {
    const w = widths?.get(c.id)
    if (w === undefined && !(i === 0 || c.locked)) return []
    const width = set?.get(c.id) ?? w
    return [width === undefined ? c : { ...c, width }]
  })
}
