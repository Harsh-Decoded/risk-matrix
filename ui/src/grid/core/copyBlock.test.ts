import { describe, expect, it } from 'vitest'
import { blockText } from './copyBlock'

describe('copied cells', () => {
  it('names the columns without their unit on Ctrl Shift C: the figures under them are rupees', () => {
    const cols = [{ header: 'Client', caption: 'Client' }, { header: 'MTM', caption: 'MTM in lakhs' }]
    const rows = [
      ['C1', 1234567.89],
      ['C2', -500],
    ] as const
    const value = (r: (typeof rows)[number], i: number) => r[i] ?? null
    expect(blockText(cols, rows, value, true)).toBe('Client\tMTM\nC1\t1234567.89\nC2\t-500')
    expect(blockText(cols, rows.slice(0, 1), value, false)).toBe('C1\t1234567.89')
  })
})
