import { describe, expect, it } from 'vitest'
import { Book } from '@/lib/live/book'
import { margin, news, state, whole } from '@/lib/live/live.fixtures'
import type { KeptLine, KeptMoment } from '@/lib/server/types'
import { concentrationOf, doubtOf, fileProblems, isShort, momentName, needsMargin, oneByOne } from './rules'

const picture = (underlyings: { underlying: number; margin: number; saved: number | null }[]) => {
  const book = new Book()
  book.take(whole())
  const lines = underlyings.map((u) => ({ segment: 'NSEFO', ...u }))
  book.take(
    news({
      underlyings: [{ id: 8, symbol: 'XYZ', price: null }],
      clients: [{ code: 'C1', positions: [], gone: [], state: state({ margin: margin({ underlyings: lines }) }) }],
    }),
  )
  return book.picture()
}
const line = (more: Partial<KeptLine>): KeptLine => ({ who: 'C1', is_account: false, name: null, peak: null, funds: null, shortfall: null, samples: [], ...more })
const moment = (more: Partial<KeptMoment> = {}): KeptMoment => ({ at: '2026-12-29T05:12:30Z', is_close: false, is_missed: false, ...more })

describe('the clients of the page Margins', () => {
  it('are those with positions, also when their margin is not known', () => {
    const { clients } = picture([])
    expect(clients.filter(needsMargin).map((c) => c.code)).toEqual(['C1', 'C2'])
  })

  it('are short of funds only when both are known', () => {
    const [c1, c2] = picture([]).clients
    expect(c1 && isShort({ ...c1, available: -1 })).toBe(true)
    expect(c1 && isShort({ ...c1, available: 0 })).toBe(false)
    expect(c2?.available).toBeNull()
    expect(c2 && isShort(c2)).toBe(false)
  })
})

describe('concentration', () => {
  it('is a share of the margins above zero', () => {
    const { clients, underlyings } = picture([
      { underlying: 7, margin: 75_00, saved: 5_00 },
      { underlying: 8, margin: 25_00, saved: null },
      { underlying: 9, margin: -10_00, saved: 0 },
    ])
    const c1 = clients.find((c) => c.code === 'C1')!
    const lines = concentrationOf(c1, underlyings)
    expect(lines.map((l) => [l.symbol, l.share, l.saved])).toEqual([
      ['ABC', 75, 5],
      ['XYZ', 25, null],
      ['', 0, 0],
    ])
    expect(concentrationOf(c1, underlyings)).toBe(lines)
  })

  it('has no line for a client without margins', () => {
    const { clients, underlyings } = picture([])
    expect(clients.flatMap((c) => concentrationOf(c, underlyings))).toEqual([])
  })
})

describe('margin files', () => {
  it('are named when they are missing or old', () => {
    const file = (segment: string, name: string | null, isOld = false) => ({ segment, name, isOld })
    expect(fileProblems([file('NSEFO', 'one.spn')])).toEqual([])
    expect(fileProblems([file('NSEFO', null), file('MCX', null), file('BSEFO', 'two.spn', true)])).toEqual([
      'There is no margin file for NSE F&O and MCX, so the margins there are missing.',
      'The margins of BSE F&O are old: they follow the file of the trading day before.',
    ])
  })
})

describe('kept margins', () => {
  it('name their moment in India time', () => {
    expect(momentName(moment())).toBe('At 10:42')
    expect(momentName(moment({ is_missed: true }))).toBe('At 10:42, missed')
    expect(momentName(moment({ at: '2026-12-29T10:00:00Z', is_close: true }))).toBe('Close 15:30')
  })

  it('say what is uncertain about them', () => {
    const peak = { margin: '10', at: '2026-12-29T05:12:30Z', is_complete: false, file: null }
    const moments = [moment(), moment({ is_missed: true }), moment({ at: '2026-12-29T10:00:00Z' })]
    const samples = [{ margin: null, is_complete: false }, null, { margin: '5', is_complete: false }]
    expect(doubtOf(line({ peak, samples }), moments)).toBe('The peak was higher, because something was missing. Not complete at 10:42 and 15:30')
    expect(doubtOf(line({ peak: { ...peak, is_complete: true }, samples: [null, null, null] }), moments)).toBeNull()
  })
})

it('a broker account saves by netting and by cross margin', () => {
  expect(oneByOne({ code: 'A1', margin: 70, isComplete: true, savedByNetting: 20, savedByCrossMargin: 10 })).toBe(100)
})
