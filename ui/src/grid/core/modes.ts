// The levels as the list of lines the grid draws: every open row shows the next table under it (title, header, rows,
// totals), all in one scroll; bands and boxed sub-tables are the same lines, drawn tied by a rail or framed. Tables are
// numbered by level: level d's table is d, the rows' table comes after the last level. A line holds a group (`level`)
// or a data row (`row`).
import type { LevelRow } from './levels'
import { flattenBands, type BandItem } from './bands'
import type { Nest } from './nest'

/** One line's content: a group of a level, or a data row (`i` = its place among the rows it came with). */
export type Node<T> = { level?: LevelRow<T>; row?: T; i: number }

export type ModeInput<T> = {
  /** the levels (null = one flat table of rows) */
  nest: Nest<T> | null
  /** the data rows in the rows table's order (the flat table, and the source of every group's rows) */
  rows: readonly T[]
  /** a group's rows in the rows table's order */
  rowsOf: (g: LevelRow<T>) => readonly T[]
  /** a data row's key (stable across ticks: the open set and the focus follow it); by place when absent */
  rowKey?: (row: T) => string
  open: ReadonlySet<string>
  /** the title line of the table under `owner` (its level `depth`; the rows' table when depth = the level count) */
  titleOf: (depth: number, owner: LevelRow<T>) => string
}

const levelNodes = <T>(groups: readonly LevelRow<T>[]): Node<T>[] => groups.map((level, i) => ({ level, i }))
const rowNodes = <T>(rows: readonly T[]): Node<T>[] => rows.map((row, i) => ({ row, i }))

function nodeKey<T>(m: ModeInput<T>) {
  return (n: Node<T>) => (n.level ? n.level.value : n.row !== undefined && m.rowKey ? m.rowKey(n.row) : `#${n.i}`)
}

export function bandItems<T>(m: ModeInput<T>): BandItem<Node<T>>[] {
  const L = m.nest?.levels.length ?? 0
  return flattenBands<Node<T>>({
    open: (owner, depth) => {
      if (!owner) return m.nest && L ? { table: 0, rows: levelNodes(m.nest.top()), title: '' } : { table: 0, rows: rowNodes(m.rows), title: '' }
      const g = owner.level
      if (!g || !m.nest) return null
      if (depth < L) {
        const kids = m.nest.children(g)
        return { table: depth, rows: levelNodes(kids), title: m.titleOf(depth, g) }
      }
      return { table: L, rows: rowNodes(m.rowsOf(g)), title: m.titleOf(L, g) }
    },
    key: nodeKey(m),
    isOpen: (k) => m.open.has(k),
    // a client with no positions has nothing under it
    canOpen: (n) => !!n.level && n.level.count > 0,
  })
}

/** The keys of every group line down to level `depth` (1 = the top groups open): Open down to a level. */
export function openKeys<T>(nest: Nest<T> | null, depth: number): Set<string> {
  const out = new Set<string>()
  if (!nest) return out
  const walk = (groups: readonly LevelRow<T>[], prefix: string, d: number) => {
    if (d >= depth) return
    for (const g of groups) {
      const k = `${prefix}${g.value}`
      out.add(k)
      walk(nest.children(g), `${k}\u0002`, d + 1)
    }
  }
  walk(nest.top(), '', 0)
  return out
}
