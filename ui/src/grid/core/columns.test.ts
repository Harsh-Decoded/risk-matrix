import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { cellText, joinColumns, resolveColumns, shownColumns, shownDecimals, toneOf } from './columns'

type R = { code: string; name: string; scrip: string; mtm: number }
const schema: GridColumn<R>[] = [
  { id: 'code', header: 'Client', width: 80, value: (r) => r.code },
  { id: 'scrip', header: 'Scrip', width: 120, value: (r) => r.scrip },
  { id: 'name', header: 'Name', width: 140, joinWith: 'code', value: (r) => r.name },
  { id: 'mtm', header: 'MTM', kind: 'number', width: 90, value: (r) => r.mtm },
]
const ids = (cols: readonly { id: string; joined?: readonly { id: string }[] }[]) => cols.map((c) => (c.joined?.length ? `${c.id}+${c.joined.map((j) => j.id).join('+')}` : c.id))

describe('live changes of a column', () => {
  const cols: GridColumn<R>[] = [
    { id: 'code', header: 'Client', live: true, value: (r) => r.code },
    { id: 'mtm', header: 'MTM', kind: 'number', colour: 'pnl', value: (r) => r.mtm },
    { id: 'ltp', header: 'LTP', kind: 'number', live: true, value: (r) => r.mtm },
    { id: 'margin', header: 'Margin', kind: 'number', value: (r) => r.mtm },
  ]
  const changes = (layout: Parameters<typeof resolveColumns>[1]) => Object.fromEntries(resolveColumns(cols, layout).map((c) => [c.id, c.changes]))

  it('flash by default where the figure moves with the market or shows gain and loss, never in words', () => {
    const flash = { effect: 'flash', up: 'gain', down: 'loss' }
    expect(changes({})).toEqual({ code: null, mtm: flash, ltp: flash, margin: null })
  })

  it('follow the column’s own format', () => {
    const got = changes({
      columns: [
        { id: 'mtm', format: { changes: { effect: 'off' } } },
        { id: 'margin', format: { changes: { effect: 'stay', up: 'info' } } },
        { id: 'code', format: { changes: { effect: 'flash' } } },
      ],
    })
    expect(got.mtm).toBeNull()
    expect(got.margin).toEqual({ effect: 'stay', up: 'info', down: 'loss' })
    expect(got.code).toBeNull()
  })
})

describe('decimals of a column', () => {
  const money: GridColumn<R>[] = [
    { id: 'mtm', header: 'MTM', kind: 'number', decimals: 0, money: true, value: (r) => r.mtm },
    { id: 'qty', header: 'Net qty', kind: 'int', value: (r) => r.mtm },
  ]

  it('keeps two in the short unit as in thousands, lakhs and crores, whether the column or the money unit picks it', () => {
    for (const cols of [resolveColumns(money, { columns: [{ id: 'mtm', format: { unit: 'short' } }] }), resolveColumns(money, {}, 'short')]) {
      const mtm = cols.find((c) => c.id === 'mtm')!
      expect(mtm.decimals).toBe(2)
      expect([12_345_678, 456_000, 78_900].map((v) => cellText(mtm, v))).toEqual(['1.23 Cr', '4.56 L', '78.90 K'])
    }
    expect(resolveColumns(money, { columns: [{ id: 'mtm', format: { unit: 'short', decimals: 0 } }] })[0]!.decimals).toBe(0)
  })

  it('shows counts whole in rupees, with two decimals in a unit that divides them', () => {
    expect(shownDecimals('int', 'rupees', undefined, 3)).toBe(0)
    expect(shownDecimals('int', 'lakhs', undefined, undefined)).toBe(2)
    expect(shownDecimals('number', 'rupees', 0, undefined)).toBe(0)
    expect(shownDecimals('number', 'short', 4, undefined)).toBe(4)
  })
})

describe('joined columns', () => {
  it('draws a column inside the host its schema names, wherever the host is, as wide as both', () => {
    const cols = joinColumns(shownColumns(resolveColumns(schema, {})))
    expect(ids(cols)).toEqual(['code+name', 'scrip', 'mtm'])
    expect(cols[0]?.width).toBe(220)
  })

  it('lets the layout separate a joined column, or join one to the column before it', () => {
    const apart = joinColumns(shownColumns(resolveColumns(schema, { columns: [{ id: 'name', join: false }] })))
    expect(ids(apart)).toEqual(['code', 'scrip', 'name', 'mtm'])
    const before = joinColumns(shownColumns(resolveColumns(schema, { columns: [{ id: 'mtm', join: true }] })))
    expect(ids(before)).toEqual(['code+name', 'scrip+mtm'])
  })

  it('keeps a joined column in its own cell when its host is hidden or it has none', () => {
    const hostHidden = joinColumns(shownColumns(resolveColumns(schema, { columns: [{ id: 'code', visible: false }] })))
    expect(ids(hostHidden)).toEqual(['scrip', 'name', 'mtm'])
    const first = joinColumns(shownColumns(resolveColumns(schema, { order: ['mtm', 'code', 'scrip', 'name'], columns: [{ id: 'mtm', join: true }] })))
    expect(ids(first)).toEqual(['mtm', 'code+name', 'scrip'])
  })
})

describe('the tone of a value', () => {
  const pnl = { colour: 'pnl' as const, live: false, kind: 'number' as const }
  const live = { colour: null, live: true, kind: 'number' as const }
  const plain = { colour: null, live: false, kind: 'number' as const }

  it('names a gain, a loss and a flat figure of a gain / loss column by its sign', () => {
    expect([12.5, -3, 0].map((v) => toneOf(pnl, v))).toEqual(['gain', 'loss', 'muted'])
  })

  it('mutes a zero figure, gives a live figure the accent and a plain figure no tone', () => {
    expect([0, 7].map((v) => toneOf(live, v))).toEqual(['muted', 'accent'])
    expect([0, 7].map((v) => toneOf(plain, v))).toEqual(['muted', undefined])
    expect(toneOf({ ...plain, kind: 'int' }, 0)).toBe('muted')
  })

  it('gives words and blanks no tone, and an id of 0 is not a flat figure', () => {
    expect([toneOf(pnl, 'BUY'), toneOf(pnl, null), toneOf(live, undefined)]).toEqual([undefined, undefined, undefined])
    expect(toneOf({ ...plain, kind: 'id' }, 0)).toBeUndefined()
  })
})
