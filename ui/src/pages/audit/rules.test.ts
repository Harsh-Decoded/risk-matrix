import { describe, expect, it } from 'vitest'
import { changeSummary, dayRange, istDate, istTime } from './rules'

describe('audit log', () => {
  it('shows moments in India time', () => {
    expect(istDate('2030-01-08T19:00:00Z')).toBe('2030-01-09')
    expect(istTime('2030-01-08T19:00:05Z')).toBe('00:30:05')
  })
  it('asks for whole days in India, the last one included', () => {
    expect(dayRange('2030-01-01', '2030-01-09')).toEqual({ from: '2029-12-31T18:30:00.000Z', until: '2030-01-09T18:30:00.000Z' })
    expect(dayRange('', '')).toEqual({})
  })
  it('sums a change up', () => {
    expect(changeSummary(null, null)).toBe('')
    expect(changeSummary({ role: 'Trader' }, { role: 'Operations' })).toBe('Role: Trader to Operations')
    expect(changeSummary(null, { rows: 12 })).toBe('Rows: 12')
    expect(changeSummary({ a: 1, b: 1, c: 1, d: 1 }, { a: 2, b: 2, c: 2, d: 2 })).toBe('A: 1 to 2, B: 1 to 2, C: 1 to 2 and 1 more')
  })
})
