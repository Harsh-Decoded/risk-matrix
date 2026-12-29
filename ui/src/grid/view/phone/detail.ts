// One line of the grid in full, as its sheet on a phone shows it: every column of the layout with something to say, not
// only those the screen has room for, and what can be done with the line.
import type { ReactNode } from 'react'
import { pathWords, type LevelRow } from '@/grid/core/levels'
import type { RowMark } from '../../core/rowMark'
import type { RowAction } from '@/grid/types'
import { cn } from '@/lib/utils'
import type { BandItem } from '../../core/bands'
import type { Node } from '../../core/modes'
import { BLANK } from '../../core/numberFormat'
import type { GridModel } from '../../useGridModel'
import { pinnedParts } from './pinned'

export type Detail = {
  title: ReactNode
  /** the title in plain words */
  label: string
  /** what else the line is called, and the groups it is in */
  under: string
  mark: RowMark | undefined
  lines: readonly { id: string; caption: string; figure: boolean; tone: string; text: string; content: ReactNode }[]
  actions: readonly RowAction[]
  /** the table under a group (null: a row, or a group with nothing under it) */
  group: LevelRow<unknown> | null
  /** the group has levels below its table */
  hasLevels: boolean
}

/** The groups a line is under, outermost first. */
function above<T>(items: readonly BandItem<Node<T>>[], item: BandItem<Node<T>>, n: Node<T>): readonly string[] {
  if (n.level) return pathWords(n.level.path.slice(0, -1))
  const title = items[item.band]
  const owner = title?.kind === 'title' ? items[title.owner] : undefined
  return owner?.kind === 'row' ? pathWords(owner.row.level?.path ?? []) : []
}

export function detailOf<T>(model: GridModel<T>, item: BandItem<Node<T>> | undefined, rowMenu?: (n: Node<T>) => readonly RowAction[]): Detail | null {
  const t = item ? model.tables[item.table] : undefined
  if (item?.kind !== 'row' || !t) return null
  const n = item.row
  const [first, ...more] = pinnedParts(t, n, model.namesOf)
  const said = new Set([first, ...more].map((p) => p?.text))
  const path = above(model.items, item, n)
  // the layout's order, as on a wide screen
  const lines = t.all
    .filter((c) => c.visible && c.locked === null)
    .map((c) => {
      const v = t.value(n, c)
      const text = t.text(n, c, v)
      return { id: c.id, caption: c.caption, figure: c.figure, tone: cn(t.tone(c, v), t.look(n, c, v)?.className), text, content: t.custom(n, c, v, text) ?? text }
    })
    // nothing to say (a client's margin on one of its stocks), or said by the title already
    .filter((l) => l.text !== '' && l.text !== BLANK && (l.figure || !said.has(l.text)))
  const g = n.level
  return {
    title: first?.content,
    label: first?.text ?? '',
    under: [more.map((p) => p.text).join(', '), path.join(' › '), g && model.nest?.narrowed(g) ? 'Counts the lines the filter leaves out' : ''].filter(Boolean).join(' · '),
    mark: model.markOfNode(n),
    lines,
    actions: rowMenu?.(n) ?? [],
    group: g && g.count > 0 ? (g as LevelRow<unknown>) : null,
    hasLevels: !!g && g.path.length < model.L,
  }
}
