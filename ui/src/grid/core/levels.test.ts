import { describe, expect, it } from 'vitest'
import { groupsBy, type GridColumn } from './gridColumn'
import { levelRows } from './levelRows.fixtures'
import { hasTotals, entityText, groupText, levelEntities } from './levels'

type R = { family: string | null; branch: string; mtm: number; ltp: number; util: number; positions: number }
const family: GridColumn<R> = { id: 'family', header: 'Family', value: (r) => r.family }
const branch: GridColumn<R> = { id: 'branch', header: 'Branch', value: (r) => r.branch }
const mtm: GridColumn<R> = { id: 'mtm', header: 'MTM', kind: 'number', money: true, value: (r) => r.mtm }
const ltp: GridColumn<R> = { id: 'ltp', header: 'LTP', kind: 'number', value: (r) => r.ltp }
const util: GridColumn<R> = { id: 'util', header: 'Utilisation percent', kind: 'number', summary: 'none', value: (r) => r.util }
const open: GridColumn<R> = { id: 'positions', header: 'Open', kind: 'int', value: (r) => r.positions }

const rows: R[] = [
  { family: 'F01', branch: 'B1', mtm: -100, ltp: 5, util: 90, positions: 2 },
  { family: 'F01', branch: 'B2', mtm: 40, ltp: 6, util: 10, positions: 1 },
  { family: null, branch: 'B1', mtm: 7, ltp: 7, util: 0, positions: 0 },
]

describe('which columns add up and which group', () => {
  it('money and counts add up; a price or a percent does not', () => {
    expect([mtm, open, ltp, util].map(hasTotals)).toEqual([true, true, false, false])
  })
  it('every column with a value groups, as rows or as tables; an action column does not', () => {
    expect([family, branch, mtm].map(groupsBy)).toEqual([true, true, true])
    expect(groupsBy({ id: 'act', header: 'Act', locked: 'start' })).toBe(false)
  })
})

describe('levelRows', () => {
  it('groups by a column, totals the additive columns, counts rows and marks, sorts by name', () => {
    const [f01, none] = levelRows(rows, family, [], [mtm, open], (r) => (r.mtm < 0 ? 'shortfall' : undefined))
    expect(f01).toMatchObject({ value: 'F01', path: ['F01'], count: 2, sums: { mtm: -60, positions: 3 }, marks: { shortfall: 1 } })
    expect(none).toMatchObject({ value: 'No family', count: 1, marks: {} })
  })
  it('a next level groups its parent rows and extends the path', () => {
    const [f01] = levelRows(rows, family, [], [mtm])
    const inner = levelRows(f01!.rows, branch, f01!.path, [mtm])
    expect(inner.map((g) => [g.path.join(' '), g.count, g.sums.mtm])).toEqual([
      ['F01 B1', 1, -100],
      ['F01 B2', 1, 40],
    ])
  })
  it('a blank value is named in words', () => {
    expect(groupText(family, rows[2]!)).toBe('No family')
  })
})

describe('level tables over entities', () => {
  // two PANs in one stock: each PAN's base repeats on its rows and counts once per PAN
  type P = { stock: string; pan: string; client: string; futeq: number; base: number; status: string }
  const stock: GridColumn<P> = { id: 'stock', header: 'Stock', entity: true, value: (r) => r.stock }
  const client: GridColumn<P> = { id: 'client', header: 'Client', value: (r) => r.client }
  const futeq: GridColumn<P> = { id: 'futeq', header: 'Futures equivalent', kind: 'number', summary: 'sum', value: (r) => r.futeq }
  const base: GridColumn<P> = { id: 'base', header: 'Base', kind: 'number', entity: true, summary: 'sum', value: (r) => r.base }
  const status: GridColumn<P> = {
    id: 'status',
    header: 'Status',
    entity: true,
    value: (r) => r.status,
    combine: (v) => (v.includes('Over base') ? `Over base, ${v.filter((x) => x === 'Over base').length} of ${v.length}` : null),
  }
  const ps: P[] = [
    { stock: 'APL', pan: 'P1', client: 'A', futeq: 100, base: 300, status: 'Within base' },
    { stock: 'APL', pan: 'P1', client: 'B', futeq: 150, base: 300, status: 'Within base' },
    { stock: 'APL', pan: 'P2', client: 'C', futeq: 60, base: 50, status: 'Over base' },
  ]
  const key = (r: P) => `${r.stock}|${r.pan}`
  const entities = levelEntities(ps, key, [stock, status])

  it('a summing figure adds up; an entity figure counts once per whole entity; statuses combine', () => {
    expect(hasTotals(futeq)).toBe(true)
    const [apl] = levelRows(ps, stock, [], [futeq, base], undefined, entities)
    expect(apl).toMatchObject({ count: 3, sums: { futeq: 310, base: 350 }, texts: { status: 'Over base, 1 of 2' } })
    // without the entities the base would count once per row
    expect(levelRows(ps, stock, [], [futeq, base])[0]!.sums.base).toBe(650)
  })

  it('a group with part of an entity leaves its figures out; one whole entity shows its own text', () => {
    const byClient = levelRows(ps, client, [], [futeq, base], undefined, entities)
    expect(byClient.map((g) => [g.value, g.sums.base, g.texts?.status])).toEqual([
      ['A', undefined, undefined],
      ['B', undefined, undefined],
      ['C', 50, 'Over base'],
    ])
  })

  it('several equal values show once; different ones without a combine show nothing', () => {
    expect(entityText({}, ['Within base', 'Within base'])).toBe('Within base')
    expect(entityText({}, ['A', 'B'])).toBeUndefined()
  })
})

describe('stub rows in level tables', () => {
  type S = { stock: string; client: string; stub: boolean; futeq: number }
  const stock: GridColumn<S> = { id: 'stock', header: 'Stock', entity: true, value: (r) => r.stock }
  const client: GridColumn<S> = { id: 'client', header: 'Client', value: (r) => r.client }
  const ss: S[] = [
    { stock: 'APL', client: 'A', stub: false, futeq: 10 },
    { stock: 'MAN', client: 'Nobody', stub: true, futeq: 0 },
  ]
  const entities = levelEntities(ss, (r) => r.stock, [], (r) => r.stub)

  it('a stock nobody holds is a group of 0 rows, and no client group at all', () => {
    expect(levelRows(ss, stock, [], [], undefined, entities).map((g) => [g.value, g.count])).toEqual([
      ['APL', 1],
      ['MAN', 0],
    ])
    expect(levelRows(ss, client, [], [], undefined, entities).map((g) => g.value)).toEqual(['A'])
  })
})
