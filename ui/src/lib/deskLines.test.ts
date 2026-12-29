import { describe, expect, it } from 'vitest'
import { amountFields, hasNobody, overtakenBy, whomFields, whomInWords, whomOf } from './deskLines'
import type { DeskLine } from './server/types'

describe('a line that the desk enters', () => {
  it('is for a client, a broker account or everyone', () => {
    const lines: DeskLine[] = [{ client: 'C1' }, { broker_account: 'B1' }, {}]
    expect(lines.map(whomInWords)).toEqual(['C1', 'broker account B1', 'every client'])
    expect(lines.map((l) => whomFields(whomOf(l)))).toEqual(lines)
    expect([hasNobody({ scope: 'client', code: '' }), hasNobody({ scope: 'everyone', code: '' })]).toEqual([true, false])
  })
  it('takes amounts with commas, and leaves out what is empty', () => {
    expect(amountFields({ a: '₹ 12,50,000', b: ' ', other: '1' }, ['a', 'b', 'c'])).toEqual({ a: '1250000' })
  })
  it('that somebody else changed or removed is said to be so', () => {
    expect(overtakenBy({ client: 'C1' }, 'line', () => 'Loss 5 %.').text).toBe('It is now: Loss 5 %. Save again to put yours in its place.')
    expect(overtakenBy(null, 'rule', () => '')).toEqual({ title: 'Somebody else removed this rule in the meantime', text: 'Save again to put yours in its place.' })
  })
})
