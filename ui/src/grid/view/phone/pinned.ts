// What a line's pinned cells say on a phone. Each pinned column is a cell of its own: its own column first (a level's
// own column says the group's names), then the columns joined into it. The first cell names the line (the cell and its
// width); all of them together name it in its sheet and in the bar under the rows.
import type { ReactNode } from 'react'
import type { LevelRow } from '@/grid/core/levels'
import { LEVEL_KEY } from '../../core/levelColumns'
import type { Node } from '../../core/modes'
import { BLANK } from '../../core/numberFormat'
import { saidOf } from '../../core/phoneColumns'
import type { AnyCol, TableView } from '../tableView'

/** One thing a pinned cell says: its words, and as the page draws it. */
export type NamePart = { text: string; content: ReactNode }

type NamesOf<T> = (g: LevelRow<T>) => readonly string[]

const named = (texts: readonly string[]): NamePart[] => texts.map((text) => ({ text, content: text }))

function partOf<T>(t: TableView<T>, n: Node<T>, c: AnyCol): NamePart {
  const v = t.value(n, c)
  const text = t.text(n, c, v)
  return { text, content: t.custom(n, c, v, text) ?? text }
}

/** What the cell of column `c` says on line `n`, in order. */
function cellParts<T>(t: TableView<T>, n: Node<T>, c: AnyCol, namesOf: NamesOf<T>): NamePart[] {
  const own = n.level && c.id === LEVEL_KEY ? named(namesOf(n.level)) : [partOf(t, n, c)]
  return c.joined?.length ? [...own, ...c.joined.map((x) => partOf(t, n, x))] : own
}

/** The parts with something to say, each once. */
const once = (parts: readonly NamePart[]): NamePart[] =>
  saidOf(
    parts.map((p) => p.text),
    BLANK,
  ).map((i) => parts[i]!)

/** What the cell that names a line says (its table's first column), the name first. */
export function nameParts<T>(t: TableView<T>, n: Node<T>, namesOf: NamesOf<T>): NamePart[] {
  const c = (t.candidates ?? t.cols)[0]
  if (c) return once(cellParts(t, n, c, namesOf))
  return n.level ? once(named(namesOf(n.level))) : []
}

/** What every pinned cell of a line says, cell after cell, the name first. */
export function pinnedParts<T>(t: TableView<T>, n: Node<T>, namesOf: NamesOf<T>): NamePart[] {
  const cols = (t.candidates ?? t.cols).filter((c, i) => i === 0 || c.pinned)
  if (cols.length) return once(cols.flatMap((c) => cellParts(t, n, c, namesOf)))
  return n.level ? once(named(namesOf(n.level))) : []
}
