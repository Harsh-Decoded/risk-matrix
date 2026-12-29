// The cells that just changed. Each new data is compared once with the last, line by line, for the columns that show
// their changes (a column's format says how); the cells read their mark while they draw.
import { useMemo, useState } from 'react'
import type { ChangeLook } from './core/columns'
import { FLASH_MS, LiveTracker } from './core/flashes'

/** A line's figures to compare: its key and the values of the watched columns, in `cols` order. */
export type LiveEntry = readonly [key: string, values: readonly unknown[]]

/**
 * The mark of a changed cell (`data-fl`): the colour of its move, then 0 / 1 while it flashes (the digit alternates with
 * the cell's own changes, so a new change restarts the animation) or s for a colour kept until the next change.
 * `version` names the data (a new rows array): each version is compared once. `view` names how the lines read
 * (formats, units, filters, levels, the layout): a new one takes the lines as they now read without comparing.
 */
export function useChanges(version: unknown, view: unknown, cols: readonly string[], entries: () => Iterable<LiveEntry>) {
  const [tracker] = useState(() => new LiveTracker(FLASH_MS))
  const colsKey = cols.join('\u0001')
  // compared while drawing, once per data version and view (the tracker ignores what it has seen); the lookup is new
  // after each, so the lines read their marks again
  return useMemo(
    () => {
      tracker.observe(version, view, cols, cols.length ? entries() : [])
      // a flash's age is read from the clock when the cell draws, so a line scrolled into view later shows no old flash
      return (key: string, col: string, look: ChangeLook): string | undefined => tracker.book.mark(key, col, look, Date.now())
    },
    // the version and the view name the entries
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [tracker, version, view, colsKey],
  )
}
