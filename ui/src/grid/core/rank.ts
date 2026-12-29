// Top / bottom N: a table keeps only the lines whose figure is among the N largest (top) or smallest (bottom) of a
// column, worked out again from the lines as they are now, so the set follows the figures as they move. Ties at the
// edge stay (the 10th and 11th largest being equal, both show); a line with no figure never counts.

export type RankDir = 'top' | 'bottom'

/** The items whose value is among the `n` largest (`top`) or smallest (`bottom`). */
export function keepRanked<R>(items: readonly R[], value: (r: R) => number | null, dir: RankDir, n: number): R[] {
  const count = Math.floor(n)
  if (count <= 0) return []
  const figures: number[] = []
  for (const r of items) {
    const v = value(r)
    if (v !== null && Number.isFinite(v)) figures.push(v)
  }
  if (!figures.length) return []
  figures.sort((a, b) => (dir === 'top' ? b - a : a - b))
  const edge = figures[Math.min(count, figures.length) - 1]!
  return items.filter((r) => {
    const v = value(r)
    return v !== null && Number.isFinite(v) && (dir === 'top' ? v >= edge : v <= edge)
  })
}

/** The count typed in the funnel's Top / Bottom N box: a whole number, at least 1. Blank or not a number: none (the box keeps its count). */
export function readCount(text: string): number | undefined {
  const t = text.trim()
  if (!t) return undefined
  const n = Number(t)
  return Number.isFinite(n) ? Math.max(1, Math.round(n)) : undefined
}
