import { describe, expect, it } from 'vitest'
import { Book } from '@/lib/live/book'
import { contract, news, position, state } from '@/lib/live/live.fixtures'
import type { ScenarioGains } from '@/lib/server/types'
import { scenarioRows, type Choice } from './rules'

/** C1 has 50 calls and 10 futures sold on one underlying, and 3 of another. C2 has closed the future. */
function positions() {
  const book = new Book()
  const contracts = [contract(1), contract(2, { kind: 'future', side: '', strike: 0, expiry: '2027-01-28' }), contract(3, { underlying: 8 })]
  const mine = [position(1, 50, 0, 0, 1000), position(2, -10, 0, 0, -2000), position(3, 3, 0, 0, null)]
  const clients = [
    { code: 'C1', positions: mine, gone: [], state: state() },
    { code: 'C2', positions: [position(2, 10, 0, 10, 700)], gone: [], state: state() },
    { code: 'C3', positions: [], gone: [], state: state() },
  ]
  const underlyings = [7, 8].map((id) => ({ id, symbol: `U${id}`, price: 100_0000 }))
  book.take(news({ whole: true, contracts, underlyings, clients }))
  return book.picture().positions
}

const gains = (more: Partial<ScenarioGains> = {}): ScenarioGains => ({
  day: '2026-12-29',
  scenarios: [{ name: 'Fall', price: '-10', counts: 'yes' }, { name: 'Rise', price: '10', counts: 'yes' }, { name: 'Crash', price: '-50', counts: 'no' }],
  contracts: [{ contract: 1, gains: [-4, 8, -5] }, { contract: 2, gains: [-10, 10, -50] }, { contract: 3, gains: null }],
  ...more,
})

const figures = (choice: Partial<Choice> = {}, of = gains()) =>
  scenarioRows(positions(), of, { basis: 'move', withoutExpiring: false, ...choice }).map((r) => [r.client.code, r.instrument?.id, r.figures, r.worstCase, r.worstOf])

describe('scenarioRows', () => {
  it('gives every position its quantity times the gain, and the client the worst sum of each underlying', () => {
    expect(figures()).toEqual([
      ['C1', 1, [-200, 400, -250], -100, 0],
      ['C1', 2, [100, -100, 500], -100, 0],
      ['C1', 3, [null, null, null], null, null],
      ['C2', 2, [0, 0, 0], 0, 0],
    ])
  })
  it('starts at the MTM of the day when that is asked for', () => {
    const [first, , unknown, closed] = figures({ basis: 'after' })
    expect(first).toEqual(['C1', 1, [-190, 410, -240], -110, 0])
    expect(unknown?.[2]).toEqual([null, null, null])
    expect(closed?.[2]).toEqual([7, 7, 7])
  })
  it('leaves out contracts that expire today', () => {
    expect(figures({ withoutExpiring: true }).map((r) => r[1])).toEqual([2, 2])
  })
  it('has no worst case when no scenario counts, and is unknown before the server has a contract', () => {
    const none = gains({ scenarios: [{ name: 'Fall', counts: 'no' }], contracts: [{ contract: 1, gains: [-4] }] })
    expect(figures({}, none).slice(0, 2)).toEqual([['C1', 1, [-200], null, null], ['C1', 2, [null], null, null]])
  })
})
