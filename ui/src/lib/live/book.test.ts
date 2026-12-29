import { describe, expect, it } from 'vitest'
import { Book, EMPTY } from './book'
import { contract, margin, mark, news, position, state, whole } from './live.fixtures'

const filled = () => {
  const book = new Book()
  book.take(whole())
  return book
}
const row = (book: Book, key: string) => book.picture().positions.find((r) => r.key === key)

describe('the book of positions', () => {
  it('is empty until the server has told everything', () => {
    expect(new Book().picture()).toBe(EMPTY)
    const { isKnown, day, positions, clients } = filled().picture()
    expect([isKnown, day, positions.length, clients.length]).toEqual([true, '2026-12-29', 4, 3])
  })

  it('has money in rupees, prices in full and quantities in lots', () => {
    const r = row(filled(), 'C1|1')
    expect(r).toMatchObject({ net: 150, lots: 3, dayMtm: 500, monthMtm: 1000, average: 90 })
    expect(r?.instrument).toMatchObject({ name: 'ABC 29-Dec-2026 100 CE', price: 100, previous: 95, strike: 100, underlying: { symbol: 'ABC', price: 101.5 } })
  })

  it('adds up a client, with what is booked in the month', () => {
    const c1 = filled().picture().clients.find((c) => c.code === 'C1')
    expect(c1).toMatchObject({ dayMtm: 300, monthMtm: 610, booked: 10, funds: 100_000, margin: null, available: null, used: null })
    expect(c1?.account).toMatchObject({ margin: 5, savedByNetting: 1 })
  })

  it('keeps every row that did not change, so that nothing is drawn twice', () => {
    const book = filled()
    const before = book.picture()
    book.take(news({ at: 2, clients: [{ code: 'C1', positions: [position(1, 100, 60, 0, 600_00)], gone: [], state: null }] }))
    const after = book.picture()
    const same = after.positions.filter((r) => before.positions.includes(r)).map((r) => r.key)
    expect(same).toEqual(['C2|1', 'C3|'])
    expect(row(book, 'C1|1')?.net).toBe(160)
    expect(after.clients.find((c) => c.code === 'C1')?.dayMtm).toBe(400)
  })

  it('gives a new price to everybody who has the contract, and a new underlying price to all its contracts', () => {
    const book = filled()
    book.take(news({ marks: [mark(1, null)] }))
    expect(row(book, 'C1|1')?.instrument?.price).toBeNull()
    expect(row(book, 'C2|1')?.instrument?.price).toBeNull()
    expect(row(book, 'C1|2')?.instrument?.price).toBe(102.5)
    book.take(news({ underlyings: [{ id: 7, symbol: 'ABC', price: 99_0000 }] }))
    expect(book.picture().positions.map((r) => r.instrument?.underlying.price)).toEqual([99, 99, 99, undefined])
  })

  it('drops positions that are gone, and a client without any keeps one row', () => {
    const book = filled()
    book.take(news({ clients: [{ code: 'C2', positions: [], gone: [1], state: null }] }))
    expect(book.picture().positions.filter((r) => r.client.code === 'C2')).toMatchObject([{ key: 'C2|', instrument: null, net: 0, dayMtm: null }])
  })

  it('starts again when everything comes new', () => {
    const book = filled()
    book.take(news({ whole: true, day: '2026-12-30' }))
    expect(book.picture()).toMatchObject({ day: '2026-12-30', positions: [], clients: [] })
  })

  it('adds the segments of an underlying, and does not know the saving when one part is not known', () => {
    const book = filled()
    const of = (saved: number | null) => margin({ underlyings: [{ segment: 'NSEFO', underlying: 7, margin: 10_00, saved: 2_00 }, { segment: 'BSEFO', underlying: 7, margin: 5_00, saved }] })
    const underlying = () => row(book, 'C1|1')?.client.margin?.underlyings.get(7)
    book.take(news({ clients: [{ code: 'C1', positions: [], gone: [], state: state({ margin: of(1_00) }) }] }))
    expect(underlying()).toEqual({ margin: 15, saved: 3 })
    book.take(news({ clients: [{ code: 'C1', positions: [], gone: [], state: state({ margin: of(null) }) }] }))
    expect(underlying()).toEqual({ margin: 15, saved: null })
  })

  it('sets the margin against the funds', () => {
    const book = filled()
    const told = (more: Parameters<typeof state>[0]) => {
      book.take(news({ clients: [{ code: 'C3', positions: [], gone: [], state: state({ margin: margin(), ...more }) }] }))
      const { available, used } = book.picture().clients.find((c) => c.code === 'C3') ?? {}
      return [available, used]
    }
    expect(told({})).toEqual([10_000, 90])
    // no share of nothing, and nothing at all without funds
    expect(told({ funds: { ledger: 0, ad_hoc: 0 } })).toEqual([-90_000, null])
    expect(told({ funds: null })).toEqual([null, null])
  })

  it('keeps the margin files and the broker accounts until there are others', () => {
    const book = filled()
    expect(book.picture().marginFiles).toEqual([])
    const all = [{ segment: 'NSEFO', name: 'one.spn', old: true }, { segment: 'MCX', name: '', old: false }]
    book.take(news({ margin_files: { all } }))
    book.take(news({ at: 2 }))
    const { marginFiles, accounts, underlyings } = book.picture()
    expect(marginFiles).toEqual([{ segment: 'NSEFO', name: 'one.spn', isOld: true }, { segment: 'MCX', name: null, isOld: false }])
    expect([accounts.get('A1')?.margin, underlyings.get(7)?.price]).toEqual([5, 101.5])
    book.take(news({ whole: true }))
    expect(book.picture()).toMatchObject({ marginFiles: [], accounts: new Map(), underlyings: new Map() })
  })

  it('counts positions without a price', () => {
    const book = filled()
    book.take(news({ clients: [{ code: 'C1', positions: [position(2, -50, 0, 0, null)], gone: [], state: null }] }))
    expect(row(book, 'C1|2')).toMatchObject({ isInDoubt: true, dayMtm: null, client: { inDoubt: 1, dayMtm: 500 } })
  })

  it('names contracts as the desk reads them, and quantities in lots stay as they are', () => {
    const book = filled()
    book.take(
      news({
        contracts: [
          contract(3, { segment: 'MCX', kind: 'future', side: '', strike: 0, lot_size: 100 }),
          contract(4, { segment: 'NSECM', kind: 'share', series: 'EQ', expiry: '', side: '', strike: 0, lot_size: 1 }),
        ],
        clients: [{ code: 'C2', positions: [position(3, 2, 0, 0, 0), position(4, 10, 0, 0, 0)], gone: [], state: null }],
      }),
    )
    expect(row(book, 'C2|3')).toMatchObject({ lots: 2, instrument: { name: 'ABC 29-Dec-2026 future', strike: null } })
    expect(row(book, 'C2|4')).toMatchObject({ lots: null, instrument: { name: 'ABC EQ', expiry: null } })
  })
})
