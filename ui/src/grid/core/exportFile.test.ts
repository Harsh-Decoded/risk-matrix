import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { resolveColumns } from './columns'
import { gridExport, tableExport } from './exportFile'
import { buildNest } from './nest'

type P = { client: string; symbol: string; mtm: number; token: number }
const rows: P[] = [
  { client: 'C1', symbol: 'NIFTY', mtm: 150000, token: 911371 },
  { client: 'C1', symbol: 'SBIN', mtm: -50000, token: 3045 },
  { client: 'C2', symbol: 'TCS', mtm: 1000, token: 11536 },
]
const schema: GridColumn<P>[] = [
  { id: 'client', header: 'Client', value: (r) => r.client },
  { id: 'symbol', header: 'Symbol', value: (r) => r.symbol },
  { id: 'mtm', header: 'MTM', kind: 'number', decimals: 0, money: true, value: (r) => r.mtm },
  { id: 'token', header: 'Token', kind: 'id', value: (r) => r.token },
  { id: 'act', header: 'Act', locked: 'end', render: () => null },
]
const now = new Date('2026-12-11T10:00:00Z')
const rowsOf = (g: { rows: P[] }) => g.rows

describe('export file', () => {
  it('writes a flat table: figures as numbers, ids as their number, action columns left out', () => {
    const cols = resolveColumns(schema, {})
    const req = gridExport({ name: 'positions.portfolio', format: 'xlsx', cols, rows, rowsOf, nest: null, levels: [], below: true, now })
    expect(req.columns.map((c) => c.caption)).toEqual(['Client', 'Symbol', 'MTM', 'Token'])
    expect(req.columns.map((c) => c.type)).toEqual(['text', 'text', 'number', 'text'])
    expect(req.rows[0]).toEqual(['C1', 'NIFTY', 150000, 911371])
    expect(req.filename).toBe('positions.portfolio-20261211-1530')
  })

  it('keeps the levels as group lines with their totals, in the column’s unit', () => {
    const cols = resolveColumns(schema, { columns: [{ id: 'mtm', format: { unit: 'lakhs', decimals: 2 } }] })
    const levels = [schema[0]!]
    const nest = buildNest({ rows, levels, sumCols: [schema[2]!] })
    const req = gridExport({ name: 'g', format: 'csv', cols, rows, rowsOf, nest, levels, below: true, now })
    expect(req.columns[2]?.caption).toBe('MTM in lakhs')
    expect(req.rows).toEqual([
      ['Client: C1 (2)', null, 1, null],
      ['C1', 'NIFTY', 1.5, 911371],
      ['C1', 'SBIN', -0.5, 3045],
      ['Client: C2 (1)', null, 0.01, null],
      ['C2', 'TCS', 0.01, 11536],
    ])
  })

  it('writes a count shown in a unit divided, as a number with the decimals it shows, under its caption', () => {
    type Q = { qty: number }
    const qty: GridColumn<Q>[] = [{ id: 'qty', header: 'Net qty', kind: 'int', value: (r) => r.qty }]
    const inLakhs = resolveColumns(qty, { columns: [{ id: 'qty', format: { unit: 'lakhs' } }] })
    const req = gridExport({ name: 'g', format: 'xlsx', cols: inLakhs, rows: [{ qty: 250_000 }], rowsOf: () => [], nest: null, levels: [], below: true, now })
    expect(req.columns).toEqual([{ caption: 'Net qty in lakhs', type: 'number', decimals: 2 }])
    expect(req.rows).toEqual([[2.5]])
    // in plain units a count stays whole
    const plain = gridExport({ name: 'g', format: 'xlsx', cols: resolveColumns(qty, {}), rows: [{ qty: 250_000 }], rowsOf: () => [], nest: null, levels: [], below: true, now })
    expect(plain.columns).toEqual([{ caption: 'Net qty', type: 'int' }])
    expect(plain.rows).toEqual([[250_000]])
  })

  describe('a table with levels below it', () => {
    const cols = resolveColumns(schema, {})
    const levels = [schema[0]!, schema[1]!]
    const nest = buildNest({ rows, levels, sumCols: [schema[2]!] })
    const c1 = nest.top()[0]!
    const write = (opts: { under?: typeof c1; below: boolean }) => gridExport({ name: 'g', format: 'xlsx', cols, rows, rowsOf, nest, levels, now, ...opts }).rows

    it('goes out alone, or with every level and row under it', () => {
      expect(write({ below: false })).toEqual([
        ['Client: C1 (2)', null, 100000, null],
        ['Client: C2 (1)', null, 1000, null],
      ])
      expect(write({ below: true }).map((l) => l[0])).toEqual(['Client: C1 (2)', '  Symbol: NIFTY (1)', 'C1', '  Symbol: SBIN (1)', 'C1', 'Client: C2 (1)', '  Symbol: TCS (1)', 'C2'])
    })

    it('starts at the group of a sub-table, its steps counted from there', () => {
      expect(write({ under: c1, below: false }).map((l) => l[0])).toEqual(['Symbol: NIFTY (1)', 'Symbol: SBIN (1)'])
      expect(write({ under: c1, below: true }).map((l) => l[0])).toEqual(['Symbol: NIFTY (1)', 'C1', 'Symbol: SBIN (1)', 'C1'])
    })

    it('is the rows under a group of the last level, and empty when a filter leaves no group', () => {
      expect(write({ under: nest.children(c1)[1]!, below: false })).toEqual([['C1', 'SBIN', -50000, 3045]])
      const none = buildNest({ rows, levels, sumCols: [schema[2]!], order: () => [] })
      expect(gridExport({ name: 'g', format: 'xlsx', cols, rows, rowsOf, nest: none, levels, below: true, now }).rows).toEqual([])
    })
  })

  it('writes one table’s own lines', () => {
    const cols = resolveColumns(schema, {})
    const req = tableExport({ name: 'Positions of C1', format: 'xlsx', cols: cols as never, lines: rows.slice(0, 1), value: (r, c) => (c.source.value as (x: P) => unknown)(r) as number, now })
    expect(req.rows).toEqual([['C1', 'NIFTY', 150000, 911371]])
    expect(req.filename).toBe('Positions-of-C1-20261211-1530')
  })
})
