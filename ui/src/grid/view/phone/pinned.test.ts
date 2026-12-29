import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { LevelRow } from '@/grid/core/levels'
import { joinColumns, resolveColumns, shownColumns } from '../../core/columns'
import { LEVEL_COUNT, LEVEL_KEY } from '../../core/levelColumns'
import { phoneColumns } from '../../core/phoneColumns'
import type { TableLayout } from '../../core/sheet'
import { levelTableView, NO_STYLES, rowsTableView, type AnyCol } from '../tableView'
import { nameParts, pinnedParts } from './pinned'

type R = { client: string; name: string; scrip: string; mtm: number }
const rowsSchema: GridColumn<R>[] = [
  { id: 'client', header: 'Client', frozen: true, value: (r) => r.client },
  { id: 'name', header: 'Name', value: (r) => r.name },
  { id: 'scrip', header: 'Scrip', frozen: true, value: (r) => r.scrip },
  { id: 'mtm', header: 'MTM', kind: 'number', value: (r) => r.mtm },
]
/** A table's columns as a phone shows them. */
function onPhone(all: readonly AnyCol[]) {
  const candidates = phoneColumns(joinColumns(shownColumns(all)), () => false)
  return { candidates, cols: candidates }
}
const rowsOn = (layout: TableLayout) => {
  const all = resolveColumns(rowsSchema, layout) as AnyCol[]
  return rowsTableView<R>(0, 'rows', all, undefined, NO_STYLES, onPhone(all))
}
const texts = (parts: readonly { text: string }[]) => parts.map((p) => p.text)
const noNames = () => []

describe('a row’s pinned cells on a phone', () => {
  // the name pinned after the client's code and joined into its cell; the contract pinned beside them
  const joined = rowsOn({ order: ['client', 'name', 'scrip', 'mtm'], columns: [{ id: 'name', pinned: true, join: true }] })
  const row = (r: Partial<R>) => ({ row: { client: 'C1', name: 'MR. SHAH', scrip: 'NIFTY', mtm: 5, ...r }, i: 0 })

  it('name the line by the first cell: its own column, then what is joined into it', () => {
    expect(texts(nameParts(joined, row({}), noNames))).toEqual(['C1', 'MR. SHAH'])
    // nothing empty, nothing twice
    expect(texts(nameParts(joined, row({ name: '' }), noNames))).toEqual(['C1'])
    expect(texts(nameParts(joined, row({ name: 'C1' }), noNames))).toEqual(['C1'])
  })

  it('say every pinned cell, cell after cell, for the line’s sheet and the bar', () => {
    expect(texts(pinnedParts(joined, row({}), noNames))).toEqual(['C1', 'MR. SHAH', 'NIFTY'])
    // a name the layout leaves in a column of its own is not among them
    expect(texts(pinnedParts(rowsOn({}), row({}), noNames))).toEqual(['C1', 'NIFTY'])
  })
})

describe('a group’s pinned cell on a phone', () => {
  const levelSchema: GridColumn<LevelRow<R>>[] = [
    { id: LEVEL_KEY, header: 'Client', frozen: true, value: (g) => g.value },
    { id: LEVEL_COUNT, header: 'Positions', kind: 'int', value: (g) => g.count },
  ]
  const group = { level: { key: 'C1', value: 'C1', path: ['C1'], count: 3, rows: [], marks: {}, sums: {} } as unknown as LevelRow<R>, i: 0 }
  const names = (g: LevelRow<R>) => [g.value, 'MR. SHAH']
  const levelOn = (layout: TableLayout) => {
    const all = resolveColumns(levelSchema, layout) as AnyCol[]
    return levelTableView<R>(0, 'level.client', all, undefined, NO_STYLES, onPhone(all))
  }

  it('says the group’s names in its level’s own column, then what the layout joins into it', () => {
    const t = levelOn({ columns: [{ id: LEVEL_COUNT, join: true }] })
    expect(texts(nameParts(t, group, names))).toEqual(['C1', 'MR. SHAH', '3'])
  })

  it('says its own column when the layout pins another one before the level’s', () => {
    const t = levelOn({ columns: [{ id: LEVEL_KEY, pinned: false }, { id: LEVEL_COUNT, pinned: true }] })
    expect(texts(nameParts(t, group, names))).toEqual(['3'])
  })
})
