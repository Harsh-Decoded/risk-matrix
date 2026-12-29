import { describe, expect, it } from 'vitest'
import type { GridColumn, GridKind } from './gridColumn'
import type { FooterSummary } from './gridColumn'
import { cellText, cellValue, resolveColumns, type Col } from './columns'
import { aggregate, footerValues, gridTotals, pageFootLines, selectionStats, statOf, TOTAL_KINDS, TOTAL_WORDS, totalFits, totalsText } from './totals'

type P = { client: string; seg: string; mtm: number; margin: number; segMargin: number }
const rows: P[] = [
  { client: 'C1', seg: 'FO', mtm: 10, margin: 1000, segMargin: 600 },
  { client: 'C1', seg: 'FO', mtm: -4, margin: 1000, segMargin: 600 },
  { client: 'C1', seg: 'CM', mtm: 6, margin: 1000, segMargin: 400 },
  { client: 'C2', seg: 'FO', mtm: 1, margin: 50, segMargin: 50 },
]
const schema: GridColumn<P>[] = [
  { id: 'mtm', header: 'MTM', kind: 'number', value: (r) => r.mtm },
  { id: 'margin', header: 'Margin', kind: 'number', entity: true, value: (r) => r.margin },
  { id: 'seg_margin', header: 'Segment margin', kind: 'number', entity: true, entityPart: (r) => r.seg, value: (r) => r.segMargin },
]
const [mtm, margin, segMargin] = resolveColumns(schema, {})

describe('totals', () => {
  it('summarises without spreading long lists', () => {
    const many = Array.from({ length: 300_000 }, (_, i) => i)
    expect(aggregate(many, 'max')).toBe(299_999)
    expect(aggregate([1, 'x', null, 3], 'count')).toBe(3)
    expect(aggregate([], 'avg')).toBeNull()
    expect(aggregate([], 'sum')).toBe(0)
    expect(aggregate([1, null], 'sum')).toBe(1)
    expect(aggregate([null, null], 'sum')).toBeNull()
    expect(aggregate([1, 2], 'none')).toBeNull()
  })

  it('adds a row figure over every row, a client figure once per client, a part figure once per part', () => {
    const opts = { entityKey: (r: P) => r.client }
    expect(aggregate(footerValues(rows, mtm!, opts), 'sum')).toBe(13)
    expect(aggregate(footerValues(rows, margin!, opts), 'sum')).toBe(1050)
    expect(aggregate(footerValues(rows, segMargin!, opts), 'sum')).toBe(1050)
  })

  it('gives the figures of a selected block', () => {
    expect(selectionStats([10, 'C1', -4, null])).toEqual({ cells: 4, figures: 2, sum: 6, avg: 3, min: -4, max: 10 })
  })
})

describe('the grid’s totals line', () => {
  // the Client table's groups on screen: their count and marked rows are the level's own columns, MTM is a rows' column
  type G = { client: string; count: number; short: number; mtm: number }
  const groups: G[] = [
    { client: 'C1', count: 3, short: 1, mtm: 12 },
    { client: 'C2', count: 1, short: 0, mtm: 1 },
  ]
  const levelCols = resolveColumns<G>(
    [
      { id: 'key', header: 'Client', value: (g) => g.client },
      { id: 'count', header: 'Positions', kind: 'int', value: (g) => g.count },
      { id: 'mark_short', header: 'Shortfall', kind: 'int', value: (g) => g.short },
      { id: 'mtm', header: 'MTM', kind: 'number', value: (g) => g.mtm },
    ],
    {},
  )
  const top = { lines: groups, value: (g: G, c: Col<G>) => cellValue(c, g) }
  const rowCol = (id: string) => [mtm, margin, segMargin].find((c) => c?.id === id)
  const opts = { entityKey: (r: P) => r.client }
  const withSummary = (id: string, summary: FooterSummary) => levelCols.map((c) => (c.id === id ? { ...c, summary } : c))

  it('totals a level’s own columns over its groups and a rows’ column over the rows', () => {
    expect(gridTotals(levelCols, rows, rowCol, opts, top)).toEqual({ count: 4, mark_short: 1, mtm: 13 })
  })

  it('gives a level’s count the summary picked for it, and none for None', () => {
    expect(gridTotals(withSummary('count', 'avg'), rows, rowCol, opts, top).count).toBe(2)
    expect(gridTotals(withSummary('count', 'max'), rows, rowCol, opts, top).count).toBe(3)
    expect(gridTotals(withSummary('count', 'none'), rows, rowCol, opts, top)).not.toHaveProperty('count')
    // any summary of a rows' column but the sum reads the groups on screen too
    expect(gridTotals(withSummary('mtm', 'max'), rows, rowCol, opts, top).mtm).toBe(12)
  })

  it('totals the rows’ own table over its rows', () => {
    expect(gridTotals([mtm!, margin!], rows, rowCol, opts)).toEqual({ mtm: 13, margin: 1050 })
  })

  // a figure that does not add up by default (a position's own margin, an underlying's margin): None until the user picks Sum
  type U = { client: string; symbol: string; own: number; und: number }
  const units: U[] = [
    { client: 'C1', symbol: 'BSE', own: 170277, und: 238388 },
    { client: 'C1', symbol: 'BSE', own: 209555, und: 238388 },
    { client: 'C1', symbol: 'SBIN', own: 50000, und: 50000 },
  ]
  const [own, und] = resolveColumns<U>(
    [
      { id: 'own', header: 'Standalone margin', kind: 'number', summary: 'none', value: (r) => r.own },
      { id: 'und', header: 'Underlying margin', kind: 'number', summary: 'none', unitOf: (r) => `${r.client}|${r.symbol}`, value: (r) => r.und },
    ],
    {},
  )
  const picked = (c: Col<U>) => ({ ...c, summary: 'sum' as const })

  it('adds a figure that does not add up by default once the user picks Sum, a unit’s figure once per unit', () => {
    expect(gridTotals([own!, und!], units, () => undefined, {})).toEqual({})
    const rowCol = (id: string) => [own, und].find((c) => c?.id === id)
    expect(gridTotals([picked(own!), picked(und!)], units, rowCol, {})).toEqual({ own: 429832, und: 288388 })
  })

  it('adds such a figure over a level’s groups on screen, as they show it', () => {
    const lines = [{ und: 238388 }, { und: 50000 }]
    const topU = { lines, value: (l: { und: number }) => l.und }
    const rowCol = (id: string) => [own, und].find((c) => c?.id === id)
    expect(gridTotals([picked(und!)], units, rowCol, {}, topU).und).toBe(288388)
  })
})

describe('the status line’s figures of a selected block', () => {
  it('counts a token as a cell, never as a figure to add up', () => {
    const token = { kind: 'id' }
    const mtm = { kind: 'number' }
    const cells = [statOf(token, 35012), statOf(mtm, 10), statOf(token, 35013), statOf(mtm, -4), statOf(token, null)]
    expect(selectionStats(cells)).toEqual({ cells: 5, figures: 2, sum: 6, avg: 3, min: -4, max: 10 })
  })

  it('keeps every other figure, those not totalled in the footer too', () => {
    expect(statOf({ kind: 'int' }, 75)).toBe(75)
    expect(statOf({ kind: 'number' }, 0.5)).toBe(0.5)
    expect(statOf({ kind: 'text' }, 'NIFTY')).toBe('NIFTY')
  })
})

describe('a page’s lines under the totals', () => {
  it('show while nothing filters, and are left out while a filter or top N is on: they cannot be narrowed by it', () => {
    const expired = [{ id: 'expired_hidden' }]
    expect(pageFootLines(expired, false)).toBe(expired)
    expect(pageFootLines(expired, true)).toEqual([])
    expect(pageFootLines(undefined, false)).toEqual([])
  })
})

describe('a totals cell', () => {
  // MTM shown in lakhs: its cells read 12.35 for 12,34,567
  const [inLakhs] = resolveColumns(schema, { columns: [{ id: 'mtm', format: { unit: 'lakhs' } }] })
  const asCells = (v: number | string) => cellText(inLakhs!, v)

  it('shows a sum as the column’s cells read, with no word before it', () => {
    expect(totalsText('sum', 1_234_567, asCells)).toEqual({ word: undefined, text: '12.35' })
  })

  it('names an average, a lowest, a highest and a count before the figure', () => {
    expect((['avg', 'min', 'max'] as const).map((k) => totalsText(k, 250_000, asCells))).toEqual([
      { word: 'Avg', text: '2.50' },
      { word: 'Min', text: '2.50' },
      { word: 'Max', text: '2.50' },
    ])
    expect(totalsText('count', 4, asCells).word).toBe('Count')
  })

  it('counts in whole numbers grouped the Indian way, whatever the column’s format', () => {
    expect(totalsText('count', 123_456, asCells)).toEqual({ word: 'Count', text: '1,23,456' })
  })

  it('shows nothing, not even its word, when there is no value', () => {
    for (const kind of ['sum', 'count'] as const) for (const v of [null, undefined, '']) expect(totalsText(kind, v, asCells)).toEqual({ word: undefined, text: '' })
  })

  it('offers Sum, Min, Max and Average for figures only, Count and None for any column', () => {
    const offered = (kind: GridKind) => TOTAL_KINDS.filter((k) => totalFits({ kind }, k)).map((k) => TOTAL_WORDS[k])
    expect(offered('number')).toEqual(['Sum', 'Min', 'Max', 'Average', 'Count', 'None'])
    expect(offered('int')).toEqual(offered('number'))
    expect(offered('text')).toEqual(['Count', 'None'])
    expect(offered('id')).toEqual(['Count', 'None'])
  })
})
