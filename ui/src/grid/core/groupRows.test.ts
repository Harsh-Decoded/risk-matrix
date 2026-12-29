import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { levelRows } from './levelRows.fixtures'
import { levelEntities, type LevelRow } from './levels'
import { groupBasis, groupRows } from './groupRows'

/**
 * A group as the shared rule makes it: without what `groupRows` alone adds (whether it holds whole clients, and the
 * words of the one client a group holds part of).
 */
const shared = <T,>(groups: LevelRow<T>[]) => groups.map(({ whole, texts, ...g }) => (whole && texts ? { ...g, texts } : g))

// clients with positions in segments; a client figure (margin), a figure of one part of a client (segment margin),
// a stub row (a client with funds and no position), marks
type P = { client: string; seg: string; symbol: string; mtm: number | null; margin: number; segMargin: number; status: string; stub?: boolean; short?: boolean }
const rows: P[] = [
  { client: 'C1', seg: 'FO', symbol: 'NIFTY', mtm: 100, margin: 1000, segMargin: 600, status: 'OK', short: true },
  { client: 'C1', seg: 'FO', symbol: 'SBIN', mtm: -40, margin: 1000, segMargin: 600, status: 'OK', short: true },
  { client: 'C1', seg: 'CM', symbol: 'SBIN', mtm: 6, margin: 1000, segMargin: 400, status: 'OK', short: true },
  { client: 'C2', seg: 'FO', symbol: 'NIFTY', mtm: null, margin: 50, segMargin: 50, status: 'Breach' },
  { client: 'C3', seg: '', symbol: '', mtm: 0, margin: 70, segMargin: 0, status: 'OK', stub: true },
]
const col = (id: keyof P, extra: Partial<GridColumn<P>> = {}): GridColumn<P> => ({ id, header: id, value: (r) => r[id] as never, ...extra })
const client = col('client', { entity: true })
const symbol = col('symbol')
const seg = col('seg')
const sumCols = [
  col('mtm', { kind: 'number', money: true }),
  col('margin', { kind: 'number', money: true, entity: true }),
  col('segMargin', { kind: 'number', money: true, entity: true, entityPart: (r) => r.seg }),
]
const status = col('status', { entity: true, combine: (v) => (v.includes('Breach') ? 'Breach' : null) })
const entities = levelEntities(rows, (r) => r.client, [status], (r) => !!r.stub)
const markOf = (r: P) => (r.short ? 'short' : undefined)

describe('group rows', () => {
  it('gives the same groups and totals as the shared level rule, level by level', () => {
    const basis = groupBasis(sumCols, entities, markOf)
    for (const by of [client, symbol, seg]) {
      const want = levelRows(rows, by, ['X'], sumCols, markOf, entities)
      const got = shared(groupRows(rows, by, ['X'], basis))
      expect(got).toEqual(want)
    }
    // and inside a group (the next level under a client)
    const c1 = groupRows(rows, client, [], basis)[0]!
    expect(shared(groupRows(c1.rows, symbol, c1.path, basis))).toEqual(levelRows(c1.rows, symbol, c1.path, sumCols, markOf, entities))
    expect(shared(groupRows(c1.rows, seg, c1.path, basis))).toEqual(levelRows(c1.rows, seg, c1.path, sumCols, markOf, entities))
  })

  it('puts a row that only carries its client in the client’s own group, also by a plain client column, and in no other', () => {
    const basis = groupBasis(sumCols, entities, markOf)
    const byCode = groupRows(rows, col('client'), [], basis)
    expect(byCode.map((g) => [g.value, g.count, g.sums.margin])).toEqual([
      ['C1', 3, 1000],
      ['C2', 1, 50],
      ['C3', 0, 70],
    ])
    expect(groupRows(rows, symbol, [], basis).map((g) => g.value)).toEqual(['NIFTY', 'SBIN'])
  })

  it('names the one client a group holds part of, and counts none of its figures', () => {
    const basis = groupBasis(sumCols, entities, markOf)
    const sbin = groupRows(rows, symbol, [], basis).find((g) => g.value === 'SBIN')!
    expect(sbin.whole).toBe(false)
    expect(sbin.texts).toEqual({ status: 'OK' })
    expect(sbin.sums.margin).toBeUndefined()
  })

  it('shows a client figure’s finer figure on groups of whole underlyings, nothing on a group that cuts one', () => {
    const und: Record<string, number> = { 'C1 NIFTY': 300, 'C1 SBIN': 800, 'C2 NIFTY': 40 }
    const finerCols = sumCols.map((c) => (c.id === 'margin' ? { ...c, finer: { part: (r: P) => r.symbol, value: (r: P) => und[`${r.client} ${r.symbol}`] ?? null } } : c))
    const basis = groupBasis(finerCols, entities, markOf)
    const c1 = groupRows(rows, client, [], basis)[0]!
    expect(c1.sums.margin).toBe(1000)
    const bySymbol = groupRows(c1.rows, symbol, c1.path, basis)
    expect(bySymbol.map((g) => [g.value, g.sums.margin])).toEqual([
      ['NIFTY', 300],
      ['SBIN', 800],
    ])
    // NIFTY across clients: each client's NIFTY margin once
    expect(groupRows(rows, symbol, [], basis).find((g) => g.value === 'NIFTY')!.sums.margin).toBe(340)
    // a segment of C1 cuts its SBIN (futures and cash): no figure
    expect(groupRows(c1.rows, seg, c1.path, basis).map((g) => [g.value, g.sums.margin])).toEqual([
      ['CM', undefined],
      ['FO', undefined],
    ])
  })

  it('works without entities', () => {
    const basis = groupBasis(sumCols, undefined)
    expect(shared(groupRows(rows, symbol, [], basis))).toEqual(levelRows(rows, symbol, [], sumCols))
  })

  it('shows the largest figure of a column whose figures do not add up, and nothing when none is known', () => {
    const basis = groupBasis([col('mtm', { kind: 'number', money: true, largest: true }), ...sumCols.slice(1)], entities)
    expect(groupRows(rows, client, [], basis).map((g) => [g.value, g.sums.mtm, g.sums.margin])).toEqual([
      ['C1', 100, 1000],
      ['C2', undefined, 50],
      ['C3', 0, 70],
    ])
    const [cash] = groupRows([{ ...rows[0]!, mtm: -7 }, { ...rows[0]!, mtm: -3 }], client, [], basis)
    expect(cash?.sums.mtm).toBe(-3)
  })

  it('reads each row’s figures once', () => {
    let reads = 0
    const counted = sumCols.map((c) => ({ ...c, value: (r: P) => (reads++, c.value!(r)) }))
    const basis = groupBasis(counted, undefined)
    groupRows(rows, symbol, [], basis)
    groupRows(rows, seg, [], basis)
    expect(reads).toBe(rows.length * counted.length)
  })
})
