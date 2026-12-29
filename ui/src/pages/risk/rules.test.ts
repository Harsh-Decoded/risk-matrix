import { describe, expect, it } from 'vitest'
import { Book } from '@/lib/live/book'
import { news, state } from '@/lib/live/live.fixtures'
import type { DeskLine } from '@/lib/server/types'
import { LIMITS } from '@/lib/server/words.gen'
import { amountInWords, draftOf, limitsInWords, lineKey, lineName, lineOf, NEW_LINE, usesOf } from './rules'

const line: DeskLine = { client: 'C1', segment: 'NSEFO', loss_percent: '5', net_exposure: '1250000', warn_percent: '80' }

describe('a line of limits', () => {
  it('comes out of the form as it went in', () => {
    const others: DeskLine[] = [{ broker_account: 'B1', margin_used_percent: '90', warn_percent: '0' }, { position: '100', warn_percent: '75.5' }]
    for (const one of [line, ...others]) expect(lineOf(draftOf(one))).toEqual(one)
  })
  it('sets no limit for one segment that only a whole client can have', () => {
    const amounts = { margin_used_percent: '90', loss_percent: '5' }
    expect(lineOf({ ...NEW_LINE, whom: { scope: 'everyone', code: 'C1' }, segment: 'MCX', amounts })).toEqual({ segment: 'MCX', loss_percent: '5' })
  })
  it('is said in words', () => {
    expect([line, { broker_account: 'B1' }, {}].map(lineName)).toEqual(['C1, NSE F&O', 'broker account B1, all segments', 'every client, all segments'].map((whom) => `the line for ${whom}`))
    expect(limitsInWords(line)).toBe('Loss of the day 5 % of funds, Net exposure ₹12,50,000. Warning from 80 % of a limit.')
    const net = LIMITS.find((l) => l.code === 'net_exposure')!
    expect(['', '12,50,000', 'much'].map((typed) => amountInWords(net, typed))).toEqual(['In rupees', '₹12,50,000', 'In rupees'])
  })
  it('stands for one client, account or everybody, and for one segment', () => {
    const lines: DeskLine[] = [line, { client: 'C1' }, { broker_account: 'C1' }, { segment: 'NSEFO' }, {}]
    expect(new Set(lines.map(lineKey)).size).toBe(lines.length)
    expect(lineKey({ ...line, loss_percent: '9' })).toBe(lineKey(line))
  })
})

describe('the use of limits', () => {
  it('keeps the rows of a client that has not changed', () => {
    const usage = { limited: 'loss', about: '', figure: 1, limit: 5, share: 20, severity: '' }
    const one = (code: string, limits = [usage]) => ({ code, positions: [], gone: [], state: state({ limits }) })
    const book = new Book()
    book.take(news({ whole: true, clients: [one('C1', [usage, { ...usage, about: 'NSE F&O' }]), one('C2')] }))
    const before = usesOf(book.picture().clients)
    book.take(news({ clients: [one('C2', [{ ...usage, share: 30 }])] }))
    const after = usesOf(book.picture().clients)
    expect(after.map((r) => r.key)).toEqual(['C1 0', 'C1 1', 'C2 0'])
    expect(after.map((r, i) => r === before[i])).toEqual([true, true, false])
  })
})
