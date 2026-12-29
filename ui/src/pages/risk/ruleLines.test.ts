import { describe, expect, it } from 'vitest'
import type { DeskLine } from '@/lib/server/types'
import { conditionInWords, draftOf, figureName, ruleInWords, ruleKey, ruleOf } from './ruleLines'

const rule: DeskLine = { name: 'Index delta', figure: 'underlying_delta', condition: '< -5000 or > 5000', severity: 'breach', clients: 'C1 C2', broker_accounts: 'B1', underlyings: 'NIFTY', message: 'Call' }

describe('a rule of the desk', () => {
  it('comes out of the form as it went in', () => {
    const short: DeskLine = { name: 'Loss', figure: 'mtm', condition: '< 0', severity: 'warning' }
    expect([rule, short].map((line) => ruleOf(draftOf(line)))).toEqual([rule, short])
  })
  it('names underlyings only for a figure of one underlying', () => {
    expect(ruleOf({ ...draftOf(rule), figure: 'mtm' }).underlyings).toBeUndefined()
  })
  it('keeps its place in small letters and capitals', () => {
    expect(ruleKey({ name: 'INDEX delta' })).toBe(ruleKey(rule))
  })
  it('is said in words', () => {
    expect(ruleInWords(rule)).toBe('Breach for C1, C2 and broker account B1: Delta in one underlying < -5,000 or > 5,000, only NIFTY.')
    expect(ruleInWords({ name: 'x', figure: 'mtm', condition: '< -500000', severity: 'warning' })).toBe('Warning for every client: MTM < -₹5,00,000.')
    expect(figureName('something_new')).toBe('Something_new')
  })
})

describe('a condition', () => {
  it('shows its amounts with their unit', () => {
    expect(conditionInWords('mtm', '< -5,00,000')).toBe('< -₹5,00,000')
    expect(conditionInWords('margin_percent', '>= 80 AND < 92.5')).toBe('>= 80 % AND < 92.5 %')
  })
  it('says what to type until it is one', () => {
    for (const typed of ['', '80', '> 80 and', '> much']) expect(conditionInWords('mtm', typed)).toBe('In rupees, such as > 80, or >= 10 and < 20')
  })
})
