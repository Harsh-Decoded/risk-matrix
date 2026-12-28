// Keyboard moves over the grid's lines. The cursor is a line's key and a column's id, so it stays on the same row while
// live rows move or tables open above it. Only data and group lines take the cursor; a sub-table's title, header and
// totals lines are stepped over. Moving to a line of another table keeps the column when that table has it. Home / End
// go to the line's first / last column, Ctrl Home / Ctrl End to the first / last cell.

export type Cursor = { key: string; col: string }
export type Move = 'up' | 'down' | 'left' | 'right' | 'home' | 'end' | 'top' | 'bottom' | 'pageUp' | 'pageDown'

export type NavLine = { key: string; table: number; kind: string }

const focusable = (l: NavLine | undefined) => !!l && l.kind === 'row'

/** The first line that takes the cursor at or after `from` going `step` (+1 / -1), or -1. */
function nextLine(lines: readonly NavLine[], from: number, step: 1 | -1): number {
  for (let i = from; i >= 0 && i < lines.length; i += step) if (focusable(lines[i])) return i
  return -1
}

/** The cursor on the first line's first column. */
export function firstCursor(lines: readonly NavLine[], colsOf: (table: number) => readonly string[]): Cursor | null {
  const i = nextLine(lines, 0, 1)
  const line = lines[i]
  const col = line ? colsOf(line.table)[0] : undefined
  return line && col !== undefined ? { key: line.key, col } : null
}

/** The column a line of `table` lands on, coming from column `col` at place `place` of another table. */
function landOn(cols: readonly string[], col: string, place: number): string | undefined {
  return cols.includes(col) ? col : cols[Math.max(0, Math.min(cols.length - 1, place))]
}

/**
 * Where a move takes the cursor (null when there is nowhere to go). `index` finds a line by key, `page` is how many
 * lines a page holds.
 */
export function moveCursor(
  lines: readonly NavLine[],
  index: (key: string) => number,
  colsOf: (table: number) => readonly string[],
  cur: Cursor | null,
  move: Move,
  page: number,
): Cursor | null {
  const at = cur ? index(cur.key) : -1
  if (!cur || at < 0) return firstCursor(lines, colsOf)
  const line = lines[at]!
  const cols = colsOf(line.table)
  const place = Math.max(0, cols.indexOf(cur.col))
  const vertical = (target: number, step: 1 | -1) => {
    let i = nextLine(lines, Math.max(0, Math.min(lines.length - 1, target)), step)
    if (i < 0) i = nextLine(lines, Math.max(0, Math.min(lines.length - 1, target)), step === 1 ? -1 : 1)
    const to = lines[i]
    if (!to) return cur
    const col = landOn(colsOf(to.table), cur.col, place)
    return col === undefined ? cur : { key: to.key, col }
  }
  switch (move) {
    case 'left':
      return { key: cur.key, col: cols[Math.max(0, place - 1)] ?? cur.col }
    case 'right':
      return { key: cur.key, col: cols[Math.min(cols.length - 1, place + 1)] ?? cur.col }
    case 'home':
      return { key: cur.key, col: cols[0] ?? cur.col }
    case 'end':
      return { key: cur.key, col: cols[cols.length - 1] ?? cur.col }
    case 'up':
      return at === 0 ? cur : vertical(at - 1, -1)
    case 'down':
      return at === lines.length - 1 ? cur : vertical(at + 1, 1)
    case 'pageUp':
      return vertical(at - page, -1)
    case 'pageDown':
      return vertical(at + page, 1)
    case 'top':
      return firstCursor(lines, colsOf) ?? cur
    case 'bottom': {
      const last = lines[nextLine(lines, lines.length - 1, -1)]
      const lastCols = last ? colsOf(last.table) : []
      const col = lastCols[lastCols.length - 1]
      return last && col !== undefined ? { key: last.key, col } : cur
    }
  }
}
