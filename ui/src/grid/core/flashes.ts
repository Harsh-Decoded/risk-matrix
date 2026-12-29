// Live changes: which cells just changed and which way. A row the stream replaced is compared with what it showed
// before, column by column, so the flash follows the direction of the change (a loss shrinking is an up tick), never
// the sign of the value. Only changed cells are remembered, and only for as long as they show.

export type Direction = 'up' | 'down'

/** How long a short flash shows. */
export const FLASH_MS = 600

/**
 * How a change shows: `flash` blinks for a moment; `stay` keeps the colour of the last move until the figure moves
 * again (a second move the same way clears it, a move the other way turns it the other colour); `off` shows nothing.
 */
export type ChangeEffect = 'flash' | 'stay' | 'off'

/**
 * A cell's last change: its direction, when it happened, how many changes the cell has had (so each change reads apart
 * from the one before it), and (for the `stay` effect) whether a second move the same way cleared it.
 */
export type Change = { dir: Direction; at: number; seq: number; cleared?: boolean }

/** How a column shows its changes, with the colour (a tone name) of each way. */
type MarkLook = { effect: Exclude<ChangeEffect, 'off'>; up: string; down: string }

/** The direction of a change from `before` to `after` (null when nothing moved or either side is not a figure). */
export function directionOf(before: unknown, after: unknown): Direction | null {
  if (typeof before !== 'number' || typeof after !== 'number') return null
  if (!Number.isFinite(before) || !Number.isFinite(after) || before === after) return null
  return after > before ? 'up' : 'down'
}

const cellKey = (row: string, col: string) => `${row}\u0001${col}`

/**
 * The changes seen per cell. `flash` is how long a change shows as a flash; the last direction of each cell stays
 * (the arrow of a tick) until the cell changes again or its row goes.
 */
export class ChangeBook {
  private readonly changes = new Map<string, Change>()

  constructor(readonly flashMs: number) {}

  record(row: string, col: string, dir: Direction, now: number): void {
    const k = cellKey(row, col)
    const before = this.changes.get(k)
    // a second move the same way clears a kept colour; the other way turns it
    const cleared = !!before && before.dir === dir && !before.cleared
    // counted per cell: a count shared by every cell could give a cell's next change the same mark as its last
    this.changes.set(k, { dir, at: now, seq: (before?.seq ?? 0) + 1, cleared })
  }

  /** The colour a cell keeps under the `stay` effect: the last move's direction, unless a same-way move cleared it. */
  kept(row: string, col: string): Direction | undefined {
    const c = this.changes.get(cellKey(row, col))
    return c && !c.cleared ? c.dir : undefined
  }

  /** The cell's last change, if any (however old: the arrow of the last tick). */
  last(row: string, col: string): Change | undefined {
    return this.changes.get(cellKey(row, col))
  }

  /** The cell's change while it still flashes. */
  flashing(row: string, col: string, now: number): Change | undefined {
    const c = this.changes.get(cellKey(row, col))
    return c && now - c.at < this.flashMs ? c : undefined
  }

  /**
   * A cell's mark (`data-fl`) when it is drawn at `now`: the colour of its last move, then 0 / 1 while it flashes (the
   * digit alternates with the cell's own changes, so each one starts the animation again) or s for a colour kept until
   * the next change. A flash lasts its time on the clock: a line drawn after that (scrolled into view) shows none.
   */
  mark(row: string, col: string, look: MarkLook, now: number): string | undefined {
    if (look.effect === 'stay') {
      const dir = this.kept(row, col)
      return dir && `${look[dir]}-s`
    }
    const c = this.flashing(row, col, now)
    return c && `${look[c.dir]}-${c.seq % 2}`
  }

  /** Forgets the cells of rows that are gone (`alive` says which rows still exist). */
  forgetRows(alive: (row: string) => boolean): void {
    for (const k of this.changes.keys()) {
      const row = k.slice(0, k.indexOf('\u0001'))
      if (!alive(row)) this.changes.delete(k)
    }
  }

  get size(): number {
    return this.changes.size
  }
}

/**
 * Watches a grid's lines across data versions: each new version's lines (key + the watched columns' values) are
 * compared with the last version's and every moved cell is recorded in the book. The same version given twice records
 * nothing the second time, so it may be called while drawing. `view` names how the lines read (formats, units,
 * filters, levels, the layout): a new view, or other watched columns, takes the lines as they now read without
 * comparing, so a figure that reads differently only because of how it is shown is not a change.
 */
export class LiveTracker {
  readonly book: ChangeBook
  private version: unknown = undefined
  private view: unknown = undefined
  private colsKey = ''
  private values = new Map<string, readonly unknown[]>()

  constructor(flashMs: number) {
    this.book = new ChangeBook(flashMs)
  }

  /** `now` is when the version is first seen (the time of its changes). */
  observe(version: unknown, view: unknown, cols: readonly string[], entries: Iterable<readonly [string, readonly unknown[]]>, now = Date.now()): void {
    const colsKey = cols.join('\u0001')
    const sameView = view === this.view && colsKey === this.colsKey
    if (version === this.version && sameView) return
    const watched = cols.map((c, i) => [c, i] as const)
    const next = new Map<string, readonly unknown[]>()
    for (const [key, vals] of entries) {
      next.set(key, vals)
      const before = sameView ? this.values.get(key) : undefined
      if (before && before !== vals) recordRowChanges(this.book, key, before, vals, watched, now)
    }
    if (this.book.size > next.size * 4) this.book.forgetRows((k) => next.has(k))
    this.version = version
    this.view = view
    this.colsKey = colsKey
    this.values = next
  }
}

/**
 * Compares a replaced row's figures with the ones it showed before and records each that moved. `cols` lists the
 * watched columns as [id, index into the value arrays]. Returns how many cells changed.
 */
export function recordRowChanges(
  book: ChangeBook,
  row: string,
  before: readonly unknown[],
  after: readonly unknown[],
  cols: readonly (readonly [string, number])[],
  now: number,
): number {
  let n = 0
  for (const [id, i] of cols) {
    const dir = directionOf(before[i], after[i])
    if (dir) {
      book.record(row, id, dir, now)
      n += 1
    }
  }
  return n
}
