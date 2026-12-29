import { describe, expect, it } from 'vitest'
import type { LiveState, LiveUsage } from '@/lib/server/types'
import { Book } from '@/lib/live/book'
import { margin, news, position, state } from '@/lib/live/live.fixtures'
import { clientMark, isInBreach } from './clientMarks'

function clientWith(more: Partial<LiveState>, positions = [position(1, 1, 0, 0, 0)]) {
  const book = new Book()
  book.take(news({ whole: true, clients: [{ code: 'C1', positions, gone: [], state: state(more) }] }))
  return book.picture().clients[0]!
}
const usage = (more: Partial<LiveUsage>): LiveUsage => ({ limited: 'margin_used', about: '', figure: 92.54, limit: 90, share: 103, severity: 'breach', ...more })

describe('the mark of a client', () => {
  it('is absent while all is well', () => {
    expect(clientMark(clientWith({ margin: margin() }))).toBeUndefined()
  })
  it('names a breached limit with its figure', () => {
    const client = clientWith({ limits: [usage({}), usage({ severity: '' })] })
    expect(clientMark(client)).toEqual({ kind: 'breach', tone: 'breach', reason: 'Margin used: 92.5 % of funds, the limit is 90 % of funds' })
    expect(isInBreach(client)).toBe(true)
  })
  it('puts breaches before warnings', () => {
    const near = usage({ limited: 'gross_exposure', about: 'NSE F&O', figure: 950_000, limit: 1_000_000, severity: 'warning' })
    expect(clientMark(clientWith({ limits: [near] }))).toMatchObject({ kind: 'warning', tone: 'warn', reason: 'Gross exposure, NSE F&O: ₹9,50,000, the limit is ₹10,00,000' })
    expect(clientMark(clientWith({ limits: [near, usage({})] }))?.reason).toMatch(/^Margin used.*Gross exposure/)
  })
  it('is a breach when the margin is more than the funds, with or without limits', () => {
    const client = clientWith({ funds: { ledger: 80_000_00, ad_hoc: 0 }, margin: margin() })
    expect(clientMark(client)).toMatchObject({ kind: 'breach', reason: 'The margin is ₹10,000 more than the funds' })
  })
  it('says when a breach cannot be worked out because the funds are missing', () => {
    expect(clientMark(clientWith({ funds: null, limits: [usage({ figure: null })] }))?.reason).toContain('cannot be said without funds')
  })
  it('e2 names every gap in the figures', () => {
    const client = clientWith({ pending: true, complete: false, margin: margin({ complete: false, missing: ['No margin file for MCX'] }) }, [position(1, 1, 0, 0, null)])
    expect(clientMark(client)).toEqual({
      kind: 'gap',
      tone: 'warn',
      reason: 'The client list does not have this code. Some positions are missing. One position has no price or currency rate. No margin file for MCX',
    })
  })
})
