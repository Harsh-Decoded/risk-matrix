// A table's columns at a phone's width: the layout's own, in its order, as a wide screen shows them (one layout for
// both, so a change on either is a change on both). Pinned columns stay at the left, each a cell of its own holding only
// the columns joined into it (by the layout or the schema); what the levels above already say (the client on each of its
// positions) is left out. A phone needs one column that names the line, so when the layout pins none its first words
// are pinned (else its first column).
import type { Col } from './columns'

export function phoneColumns<R>(
  /** the table's shown columns, joined ones inside their hosts, in the layout's order */
  cols: readonly Col<R>[],
  /** a column the lines above already say */
  said: (c: Col<R>) => boolean,
): Col<R>[] {
  const left = cols.filter((c) => !said(c))
  // every column said above: the table still shows its own
  const use = left.length ? left : [...cols]
  // pinned columns lead, as on a wide screen (a joined column that found no host keeps a cell of its own at the end)
  if (use.some((c) => c.pinned)) return [...use.filter((c) => c.pinned), ...use.filter((c) => !c.pinned)]
  const name = use.find((c) => !c.figure && !c.locked) ?? use[0]
  return name ? [{ ...name, pinned: true }, ...use.filter((c) => c !== name)] : []
}

/** Which of a pinned cell's texts it says, in order: not an empty one, nor one it said already (a contract's name twice). */
export function saidOf(texts: readonly string[], blank: string): number[] {
  const out: number[] = []
  for (const [i, t] of texts.entries()) if (t !== '' && t !== blank && !out.some((j) => texts[j] === t)) out.push(i)
  return out
}

/**
 * What else each level's value is called (by level id): the columns drawn in the level column's cell of the rows' table,
 * joined by the layout or by the screen (a client's name with its code), and a column the screen joins to it whose cell is
 * hidden. A phone's level line says them, and the tables under it leave them out. `cells`: the rows' table's shown
 * columns as joined; `all`: every column of the rows' table.
 */
export function alsoNamedBy<R>(levels: readonly string[], cells: readonly Col<R>[], all: readonly Col<R>[]): Col<R>[][] {
  return levels.map((id) => {
    const drawn = cells.find((c) => c.id === id)?.joined ?? []
    const named = all.filter((c) => c.join && c.source.joinWith === id && !drawn.some((d) => d.id === c.id))
    return [...drawn, ...named]
  })
}
