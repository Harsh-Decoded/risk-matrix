import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { levelEntities } from './levels'
import { buildNest } from './nest'
import { bandItems, openKeys, type ModeInput } from './modes'

type P = { id: string; client: string; symbol: string; mtm: number }
const rows: P[] = [
  { id: 'p1', client: 'C1', symbol: 'NIFTY', mtm: 100 },
  { id: 'p2', client: 'C1', symbol: 'SBIN', mtm: -40 },
  { id: 'p3', client: 'C2', symbol: 'NIFTY', mtm: 25 },
]
const col = (id: keyof P, extra: Partial<GridColumn<P>> = {}): GridColumn<P> => ({ id, header: id, value: (r) => r[id], ...extra })
const nest = buildNest({ rows, levels: [col('client'), col('symbol')], sumCols: [col('mtm', { kind: 'number', money: true })] })
const input = (open: string[] = []): ModeInput<P> => ({
  nest,
  rows,
  rowsOf: (g) => g.rows,
  rowKey: (r) => r.id,
  open: new Set(open),
  titleOf: (depth, owner) => `${depth === 2 ? 'Positions' : 'Underlying'} of ${owner.path.join(' › ')}`,
})
const shape = (items: { kind: string; table: number; depth: number }[]) => items.map((i) => `${i.kind}${i.table}.${i.depth}`)

describe('sub-table modes', () => {
  it('bands: an open client shows its underlying table, an open underlying its positions', () => {
    const items = bandItems(input(['C1', 'C1\u0002NIFTY']))
    expect(shape(items)).toEqual(['row0.0', 'title1.1', 'head1.1', 'row1.1', 'title2.2', 'head2.2', 'row2.2', 'foot2.2', 'row1.1', 'foot1.1', 'row0.0'])
    const title = items[4]
    expect(title?.kind === 'title' && title.text).toBe('Positions of C1 › NIFTY')
    expect(items[6]?.key).toBe('C1\u0002NIFTY\u0002p1')
  })

  it('bands with no levels: one flat table of rows', () => {
    const items = bandItems({ ...input(), nest: null })
    expect(shape(items)).toEqual(['row0.0', 'row0.0', 'row0.0'])
    expect(items.map((i) => i.key)).toEqual(['p1', 'p2', 'p3'])
  })

  it('bands: a group whose next level kept none of its groups shows that table empty, never its rows', () => {
    // the Underlying table keeps MTM above 50: C1 keeps NIFTY, C2's only underlying is cut
    const cut = buildNest({
      rows,
      levels: [col('client'), col('symbol')],
      sumCols: [col('mtm', { kind: 'number', money: true })],
      order: (groups, depth) => (depth === 1 ? groups.filter((g) => (g.sums.mtm ?? 0) > 50) : groups),
    })
    const bands = bandItems({ ...input(['C1', 'C2']), nest: cut })
    expect(bands.filter((i) => i.kind === 'row' && i.row.row !== undefined)).toEqual([])
    expect(shape(bands)).toEqual(['row0.0', 'title1.1', 'head1.1', 'row1.1', 'foot1.1', 'row0.0', 'title1.1', 'head1.1', 'foot1.1'])
  })

  it('a client with no positions is a line that opens nothing', () => {
    const idle: P = { id: '', client: 'C9', symbol: '', mtm: 0 }
    const all = [...rows, idle]
    const entities = levelEntities(all, (r) => r.client, [], (r) => r === idle)
    const withIdle = buildNest({ rows: all, levels: [col('client'), col('symbol')], sumCols: [], entities })
    const items = bandItems({ ...input(['C9']), nest: withIdle, rowsOf: (g) => g.rows.filter((r) => r !== idle) })
    const last = items[items.length - 1]
    expect(last?.kind === 'row' && [last.row.level?.value, last.canOpen, last.open]).toEqual(['C9', false, false])
  })

  it('opens every group down to a level, with the keys the lines use', () => {
    expect([...openKeys(nest, 1)]).toEqual(['C1', 'C2'])
    const keys = openKeys(nest, 2)
    expect(keys.has('C1\u0002NIFTY')).toBe(true)
    // the same keys open the bands
    const items = bandItems(input([...keys]))
    expect(items.filter((i) => i.kind === 'title')).toHaveLength(5)
    expect(openKeys(null, 3).size).toBe(0)
  })
})
