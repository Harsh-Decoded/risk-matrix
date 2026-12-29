import { describe, expect, it } from 'vitest'
import { bandChain, bandId, flattenBands, type BandSource } from './bands'

// three levels: clients → underlyings → positions
type R = { id: string; kids?: R[] }
const tree: R[] = [
  {
    id: 'C1',
    kids: [
      { id: 'NIFTY', kids: [{ id: 'p1' }, { id: 'p2' }] },
      { id: 'SBIN', kids: [{ id: 'p3' }] },
    ],
  },
  { id: 'C2', kids: [{ id: 'TCS', kids: [{ id: 'p4' }] }] },
]

const source = (open: Set<string>): BandSource<R> => ({
  open: (owner, depth) => (owner === null ? { table: 0, rows: tree, title: 'Clients' } : owner.kids ? { table: depth, rows: owner.kids, title: `of ${owner.id}` } : null),
  key: (r) => r.id,
  isOpen: (k) => open.has(k),
  canOpen: (r) => !!r.kids,
})

describe('bands', () => {
  it('lists the top table alone while nothing is open', () => {
    const items = flattenBands(source(new Set()))
    expect(items.map((i) => i.kind)).toEqual(['row', 'row'])
    expect(items.every((i) => i.kind === 'row' && i.canOpen && !i.open)).toBe(true)
  })

  it('opens a band under its row: title, header, rows, totals', () => {
    const items = flattenBands(source(new Set(['C1'])))
    expect(items.map((i) => `${i.kind}:${i.depth}`)).toEqual(['row:0', 'title:1', 'head:1', 'row:1', 'row:1', 'foot:1', 'row:0'])
    const title = items[1]
    expect(title?.kind === 'title' && title.owner).toBe(0)
    expect(title?.kind === 'title' && title.end).toBe(5)
    expect(items[3]?.table).toBe(1)
  })

  it('nests bands and keys rows by their path', () => {
    const c1 = 'C1'
    const nifty = `C1\u0002NIFTY`
    const items = flattenBands(source(new Set([c1, nifty])))
    const kinds = items.map((i) => `${i.kind}:${i.depth}`)
    expect(kinds).toEqual(['row:0', 'title:1', 'head:1', 'row:1', 'title:2', 'head:2', 'row:2', 'row:2', 'foot:2', 'row:1', 'foot:1', 'row:0'])
    expect(items[6]?.key).toBe(`C1\u0002NIFTY\u0002p1`)
    // the same underlying under another client is another row
    expect(new Set(items.map((i) => i.key)).size).toBe(items.length)
  })

  it('names the bands an item sits in, outermost first', () => {
    const items = flattenBands(source(new Set(['C1', `C1\u0002NIFTY`])))
    // p1 (index 6) is in NIFTY's band (title 4) inside C1's band (title 1)
    expect(bandChain(items, 6)).toEqual([1, 4])
    expect(bandChain(items, 4)).toEqual([1, 4])
    expect(bandChain(items, 9)).toEqual([1])
    expect(bandChain(items, 0)).toEqual([])
    expect(bandChain(items, 11)).toEqual([])
  })

  it('stops at the deepest level allowed', () => {
    const items = flattenBands(source(new Set(['C1', `C1\u0002NIFTY`])), 1)
    expect(items.filter((i) => i.kind === 'title')).toHaveLength(1)
  })
})

describe('band ids', () => {
  it('names a band by the key of the row that opened it, the top table by nothing', () => {
    expect(bandId({ key: 'F-APM', band: -1 })).toBe('')
    expect(bandId({ key: 'F-APM\u0002C130', band: 3 })).toBe('F-APM\u0002')
    expect(bandId({ key: 'F-APM\u0002C130\u0002title', band: 4 })).toBe('F-APM\u0002C130\u0002')
  })
})
