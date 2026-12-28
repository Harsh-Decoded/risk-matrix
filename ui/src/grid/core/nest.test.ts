import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { levelEntities } from './levels'
import { GroupKeeper, buildNest } from './nest'

type P = { client: string; family: string; symbol: string; mtm: number; margin: number }
const rows: P[] = [
  { client: 'C1', family: 'F1', symbol: 'NIFTY', mtm: 100, margin: 1000 },
  { client: 'C1', family: 'F1', symbol: 'SBIN', mtm: -40, margin: 1000 },
  { client: 'C2', family: 'F1', symbol: 'NIFTY', mtm: 25, margin: 500 },
  { client: 'C3', family: 'F2', symbol: 'TCS', mtm: 5, margin: 70 },
]
const col = (id: keyof P, extra: Partial<GridColumn<P>> = {}): GridColumn<P> => ({ id, header: id, value: (r) => r[id], ...extra })
const family = col('family')
const client = col('client', { entity: true })
const symbol = col('symbol')
const mtm = col('mtm', { kind: 'number', money: true })
const margin = col('margin', { kind: 'number', money: true, entity: true })

describe('nest', () => {
  it('groups the first level and totals every additive column', () => {
    const nest = buildNest({ rows, levels: [family, client, symbol], sumCols: [mtm] })
    expect(nest.top().map((g) => [g.value, g.count, g.sums.mtm])).toEqual([
      ['F1', 3, 85],
      ['F2', 1, 5],
    ])
  })

  it('opens a group into the next level and keeps the path', () => {
    const nest = buildNest({ rows, levels: [family, client, symbol], sumCols: [mtm] })
    const f1 = nest.top()[0]!
    const clients = nest.children(f1)
    expect(clients.map((g) => g.value)).toEqual(['C1', 'C2'])
    expect(nest.children(clients[0]!).map((g) => g.path)).toEqual([
      ['F1', 'C1', 'NIFTY'],
      ['F1', 'C1', 'SBIN'],
    ])
    // the same group asked again is the same list (worked out once)
    expect(nest.children(f1)).toBe(clients)
    // nothing under the last level
    expect(nest.children(nest.children(clients[0]!)[0]!)).toEqual([])
  })

  it('counts a whole client figure once per client', () => {
    const entities = levelEntities(rows, (r) => r.client, [])
    const nest = buildNest({ rows, levels: [family, client], sumCols: [mtm, margin], entities })
    const f1 = nest.top()[0]!
    // C1's margin once (1000) + C2's (500)
    expect(f1.sums.margin).toBe(1500)
    expect(nest.children(f1).map((g) => g.sums.margin)).toEqual([1000, 500])
  })

  it('totals the groups a filter left by the same rule: a client’s figure once, never one of a client cut in two', () => {
    const entities = levelEntities(rows, (r) => r.client, [])
    const nest = buildNest({ rows, levels: [family, client, symbol], sumCols: [mtm, margin], entities })
    const clients = nest.children(nest.top()[0]!)
    const shown = clients.filter((g) => g.value === 'C1')
    expect([nest.over(shown).count, nest.over(shown).sums]).toEqual([2, { mtm: 60, margin: 1000 }])
    // the same list asked again is worked out once
    expect(nest.over(shown)).toBe(nest.over(shown))
    // one of C1's two stocks: its own MTM, and no margin (that is the whole client's)
    const stocks = nest.children(clients[0]!).filter((g) => g.value === 'SBIN')
    expect(nest.over(stocks).sums).toEqual({ mtm: -40 })
    expect(nest.over([]).sums).toEqual({})
  })

  it('knows where a level’s filter left groups out', () => {
    const levels = [family, client]
    const whole = buildNest({ rows, levels, sumCols: [mtm], order: (g) => [...g].reverse() })
    expect([whole.narrowed(null), ...whole.top().map((g) => whole.narrowed(g))]).toEqual([false, false, false])
    const noC2 = buildNest({ rows, levels, sumCols: [mtm], order: (g) => g.filter((x) => x.value !== 'C2') })
    expect([noC2.narrowed(null), ...noC2.top().map((g) => noC2.narrowed(g))]).toEqual([false, true, false])
    const noF2 = buildNest({ rows, levels, sumCols: [mtm], order: (g) => g.filter((x) => x.value !== 'F2') })
    expect(noF2.narrowed(null)).toBe(true)
  })

  it('lists every group of a deeper level under a group', () => {
    const nest = buildNest({ rows, levels: [family, client, symbol], sumCols: [mtm] })
    const f1 = nest.top()[0]!
    expect(nest.under(f1, 3).map((g) => g.path.slice(1).join(' › '))).toEqual(['C1 › NIFTY', 'C1 › SBIN', 'C2 › NIFTY'])
    expect(nest.under(f1, 1)).toEqual([f1])
  })

  it('orders groups the way the table is sorted', () => {
    const nest = buildNest({ rows, levels: [family], sumCols: [mtm], order: (g) => [...g].sort((a, b) => (a.sums.mtm ?? 0) - (b.sums.mtm ?? 0)) })
    expect(nest.top().map((g) => g.value)).toEqual(['F2', 'F1'])
  })

  it('keeps the last build\u2019s group objects where the rows are the very same, and only there', () => {
    const keeper = new GroupKeeper<P>()
    // the grid hands the same level and column lists on every tick
    const levels = [family, client]
    const sumCols = [mtm]
    const first = buildNest({ rows, levels, sumCols, keeper })
    const [f1, f2] = first.top()
    const c1 = first.children(f1!)[0]!
    // a tick: one row of F2 changes (a new object), the rest are the same objects
    const next = [...rows.slice(0, 3), { ...rows[3]!, mtm: 9 }]
    const second = buildNest({ rows: next, levels, sumCols, keeper })
    expect(second.top()[0]).toBe(f1)
    expect(second.children(f1!)[0]).toBe(c1)
    expect(second.top()[1]).not.toBe(f2)
    expect(second.top()[1]?.sums.mtm).toBe(9)
    // other rules (another added column) make every group again
    const third = buildNest({ rows: next, levels, sumCols: [mtm, margin], keeper })
    expect(third.top()[0]).not.toBe(f1)
  })

  it('makes every group again when a client gains or loses a row', () => {
    const keeper = new GroupKeeper<P>()
    const levels = [family]
    const sumCols = [margin]
    const key = (r: P) => r.client
    const texts: GridColumn<P>[] = []
    const first = buildNest({ rows, levels, sumCols, entities: levelEntities(rows, key, texts), keeper })
    const f1 = first.top()[0]
    const more = [...rows, { client: 'C3', family: 'F2', symbol: 'INFY', mtm: 1, margin: 70 }]
    const second = buildNest({ rows: more, levels, sumCols, entities: levelEntities(more, key, texts), keeper })
    expect(second.top()[0]).not.toBe(f1)
    // and keeps them while the book stays the same
    const third = buildNest({ rows: more, levels, sumCols, entities: levelEntities(more, key, texts), keeper })
    expect(third.top()[0]).toBe(second.top()[0])
  })
})
