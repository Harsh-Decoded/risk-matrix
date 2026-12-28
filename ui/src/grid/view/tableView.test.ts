import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import { resolveColumns } from '../core/columns'
import { compileRules } from '../core/styles'
import { NO_STYLES, rowsTableView } from './tableView'

type R = { side: string; mtm: number; ltp: number }
const schema: GridColumn<R>[] = [
  { id: 'side', header: 'Side', value: (r) => r.side },
  { id: 'mtm', header: 'MTM', kind: 'number', colour: 'pnl', value: (r) => r.mtm },
  { id: 'ltp', header: 'LTP', kind: 'number', live: true, value: (r) => r.ltp },
]
const line = (r: R) => ({ row: r, i: 0 })

describe('a cell’s colour', () => {
  const table = rowsTableView<R>(0, 'rows', resolveColumns(schema, {}), undefined)
  const [side, mtm, ltp] = table.all

  it('draws a gain green, a loss red and a flat figure grey in a gain / loss column', () => {
    expect([10, -4, 0].map((v) => table.tone(mtm!, v))).toEqual(['text-success', 'text-destructive', 'text-muted-foreground'])
  })

  it('draws a live figure in the accent, a zero grey and words in no colour of their own', () => {
    expect([table.tone(ltp!, 101.5), table.tone(ltp!, 0)]).toEqual(['text-primary', 'text-muted-foreground'])
    expect(table.tone(side!, 'BUY')).toBe('')
  })
})

describe('a cell’s and a row’s look from the format and the style rules', () => {
  const all = resolveColumns(schema, { columns: [{ id: 'side', format: { values: { BUY: 'gain', SELL: 'loss' } } }, { id: 'mtm', format: { bold: true } }] })
  const rules = compileRules(
    [
      { id: 'big', column: 'mtm', when: { field: 'mtm', op: 'gt', value: 100 }, text: 'info', ground: 'gain' },
      { id: 'losing', column: '*', when: { field: 'mtm', op: 'lt', value: 0 }, text: 'muted', ground: 'loss' },
    ],
    (field) => (field === 'side' ? 'text' : 'number'),
    '2026-12-13',
  )
  const table = rowsTableView<R>(0, 'rows', all, undefined, { rules })
  const [side, mtm] = table.all

  it('makes a column bold and draws its words in their colours, as its format says', () => {
    const row = line({ side: 'SELL', mtm: 5, ltp: 1 })
    expect(table.look(row, mtm!, 5)?.className).toBe('font-semibold')
    expect(table.look(row, side!, 'SELL')?.className).toBe('text-destructive')
    expect(table.look(row, side!, 'HOLD')).toBeNull()
  })

  it('gives a cell the colour and the opaque ground of a rule that holds', () => {
    expect(table.look(line({ side: 'BUY', mtm: 250, ltp: 1 }), mtm!, 250)?.className).toBe('font-semibold text-info bg-[color-mix(in_oklab,var(--success)_16%,var(--card))]')
  })

  it('gives a whole row the colour and the ground of a whole-row rule that holds, none otherwise', () => {
    expect(table.rowLook(line({ side: 'BUY', mtm: -3, ltp: 1 }))).toEqual({ ground: 'bg-[color-mix(in_oklab,var(--destructive)_16%,var(--card))]', text: 'text-muted-foreground' })
    expect(table.rowLook(line({ side: 'BUY', mtm: 3, ltp: 1 }))).toBeNull()
  })
})

describe('a row’s cell under levels', () => {
  type P = { pos: string; margin: number; own: number | null }
  const cols: GridColumn<P>[] = [
    { id: 'pos', header: 'Position', value: (r) => r.pos },
    { id: 'margin', header: 'Margin', kind: 'number', value: (r) => r.margin },
  ]
  const row: P = { pos: 'BSE FUT', margin: 3427204, own: 209555 }
  const at = (n: number | null | undefined) => {
    const t = rowsTableView<P>(0, 'rows', resolveColumns(cols, {}), undefined, NO_STYLES, undefined, (r, c) => (c.id === 'margin' ? (n === 0 ? r.own : n) : undefined))
    return t.value({ row, i: 0 }, t.all[1]!)
  }

  it('shows the row’s own value, a figure put in its place, or nothing', () => {
    expect(at(undefined)).toBe(3427204)
    expect(at(0)).toBe(209555)
    expect(at(null)).toBeNull()
  })
})
