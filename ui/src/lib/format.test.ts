import { describe, expect, it } from 'vitest'
import { fmtClock, fmtDate, fmtTime, istDate, istTime, istToday } from './format'

describe('times in India', () => {
  it('formats instants in IST whatever the browser zone', () => {
    // 09:02:07 UTC = 14:32:07 IST
    expect(fmtTime('2026-10-19T09:02:07Z')).toBe('19-Oct-2026 14:32:07 IST')
    expect(fmtClock('2026-10-19T09:02:07Z')).toBe('14:32:07 IST')
    // crossing midnight: 20:00 UTC on the 19th is 01:30 IST on the 20th
    expect(fmtTime(Date.UTC(2026, 9, 19, 20, 0, 0))).toBe('20-Oct-2026 01:30:00 IST')
    expect(istDate('2030-01-08T19:00:00Z')).toBe('2030-01-09')
    expect(istTime('2030-01-08T19:00:05Z')).toBe('00:30:05')
    expect(istToday(new Date(Date.UTC(2026, 9, 19, 20, 0, 0)))).toBe('2026-10-20')
  })

  it('formats calendar dates without any time zone shift', () => {
    expect(fmtDate('2026-11-23')).toBe('23-Nov-2026')
    expect(fmtDate('2026-01-05T00:00:00Z')).toBe('05-Jan-2026')
    expect(fmtDate(null)).toBe('—')
    expect(fmtTime(null)).toBe('—')
  })
})
