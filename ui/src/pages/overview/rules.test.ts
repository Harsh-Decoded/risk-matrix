import { describe, expect, it } from 'vitest'
import { Book, type Picture } from '@/lib/live/book'
import { margin, news, position, state, whole } from '@/lib/live/live.fixtures'
import type { DayResult, Health } from '@/lib/server/types'
import { resultIn, shortResultIn, sizeIn } from '@/lib/money'
import { barsOf, fundsInWords, largestLosses, missingNow, mostUsed, noticesOf, ticks, totalsOf } from './rules'

function picture(...more: Parameters<typeof news>): Picture {
  const book = new Book()
  book.take(whole())
  book.take(news(...more))
  return book.picture()
}
const day = (date: string, mtm: string | null, more: Partial<DayResult> = {}): DayResult => ({ day: date, mtm, missing: [], is_complete: true, ...more })

describe('the totals', () => {
  it('add the figures of all clients', () => {
    expect(totalsOf(picture().clients)).toEqual({ mtm: 300, month: 610, margin: null, short: 0, unsure: 2, clients: 2 })
  })
  it('count who has less funds than margin', () => {
    const { clients } = picture({ clients: [{ code: 'C1', positions: [], gone: [], state: state({ funds: { ledger: 80_000_00, ad_hoc: 0 }, margin: margin() }) }] })
    expect(totalsOf(clients)).toMatchObject({ margin: 90_000, short: 1 })
  })
  it('do not say that all is well while something is not known', () => {
    const all = { mtm: 0, month: 0, margin: 100, short: 0, unsure: 0, clients: 9 }
    expect(fundsInWords(all)).toBe('Nobody has less funds than margin')
    expect(fundsInWords({ ...all, unsure: 3 })).toBe('Nobody has less funds than margin, not known for 3')
    expect(fundsInWords({ ...all, short: 2, unsure: 1 })).toBe('2 clients have less funds than margin, not known for 1')
    expect(fundsInWords({ ...all, margin: null })).toBe('No margin has been calculated yet')
  })
})

describe('the days of the month', () => {
  it('end with the present day, and the total runs through them', () => {
    const bars = barsOf([day('2026-12-24', '100.50'), day('2026-12-28', '-300')], '2026-12-29', 50, null)
    expect(bars.map((b) => [b.day, b.mtm, b.running, b.isToday])).toEqual([
      ['2026-12-24', 100.5, 100.5, false],
      ['2026-12-28', -300, -199.5, false],
      ['2026-12-29', 50, -149.5, true],
    ])
  })
  it('say what they do not know', () => {
    const [never, part, doubt] = barsOf([day('2026-12-24', null), day('2026-12-25', '1', { missing: ['MCX', 'NSECD'] }), day('2026-12-28', '1', { is_complete: false })], '2026-12-29', 0, null)
    expect(never).toMatchObject({ mtm: null, running: 0, missing: 'This day was not closed' })
    expect(part?.missing).toMatch(/^MCX, .* were not closed$/)
    expect(doubt?.missing).toContain('is missing')
  })
  it('have the present day once, also when a newer day is known already', () => {
    expect(barsOf([day('2026-12-29', '7')], '2026-12-29', 5, null)).toHaveLength(1)
  })
  it('say so when the present figure is without something', () => {
    const now = picture({ missing_sources: ['First system'] })
    expect(missingNow(picture())).toBeNull()
    expect(barsOf([], '2026-12-29', 5, missingNow(now))[0]?.missing).toContain('is missing')
  })
})

it('an axis has a few round numbers', () => {
  expect(ticks(-130, 390)).toEqual([0, 200])
  expect(ticks(0, 0)).toEqual([0])
  expect(ticks(-1e6, 3e6)).toEqual([-1e6, 0, 1e6, 2e6, 3e6])
})

describe('the clients to look at first', () => {
  it('are those with a loss, the largest first', () => {
    const { clients } = picture({
      clients: [
        { code: 'C2', positions: [position(1, 1, 0, 0, -5_00)], gone: [], state: null },
        { code: 'C3', positions: [position(1, 1, 0, 0, -9_00)], gone: [], state: null },
      ],
    })
    expect(largestLosses(clients).map((c) => c.code)).toEqual(['C3', 'C2'])
  })
  it('and those who use the most of their funds, before them who has a margin and no funds', () => {
    const { clients } = picture({
      clients: [
        { code: 'C1', positions: [], gone: [], state: state({ margin: margin() }) },
        { code: 'C2', positions: [], gone: [], state: state({ funds: { ledger: 0, ad_hoc: 0 }, margin: margin() }) },
      ],
    })
    expect(mostUsed(clients).map((c) => c.code)).toEqual(['C2', 'C1'])
  })
})

describe('the notices', () => {
  it('are absent when all is well', () => {
    expect(noticesOf(picture(), undefined)).toEqual([])
  })
  it('name what is missing and where to look', () => {
    const now = picture({
      missing_sources: ['First system'],
      margin_files: { all: [{ segment: 'NSEFO', name: '', old: false }, { segment: 'MCX', name: 'file', old: true }] },
      clients: [{ code: 'C1', positions: [position(1, 100, 0, 0, null)], gone: [], state: state({ complete: false }) }],
    })
    const health = { at: '', programs: [{ name: 'intake', state: 'failed', problem: 'x', version: null, started_at: null, checks: [] }] } satisfies Health
    expect(noticesOf(now, health).map((n) => [n.isBad, n.text, n.page])).toEqual([
      [true, 'Trades cannot be read: First system', '/trades'],
      [true, 'There is no margin file: NSE F&O', '/margins'],
      [false, 'The margin file is of the day before: MCX', '/margins'],
      [false, 'One position has no price or currency rate', '/positions'],
      [false, 'The figures of one client are not complete', '/portfolio'],
      [true, 'The program intake has failed or reports a failure', '/health'],
    ])
  })
})

describe('an amount', () => {
  it('has the unit that the user has picked, and its sign', () => {
    expect([resultIn('rupee', 2592235.4), resultIn('lakh', -2592235), resultIn('crore', 2592235)]).toEqual(['+25,92,235', '−25.92 L', '+0.26 Cr'])
    expect([resultIn('rupee', -0.3), sizeIn('rupee', 90_000)]).toEqual(['0', '90,000'])
  })
  it('is short on an axis', () => {
    expect([shortResultIn('rupee', 15_000_000), shortResultIn('rupee', -250_000), shortResultIn('rupee', 500), shortResultIn('lakh', 0)]).toEqual(['+1.5 Cr', '−2.5 L', '+500', '0'])
  })
})
