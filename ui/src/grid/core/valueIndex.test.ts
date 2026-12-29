import { describe, expect, it } from 'vitest'
import { compileFilter, listCond, type FilterKind, type Scalar } from '@/lib/filters'
import { fmtDate } from '@/lib/format'
import { entryKey, filterValue, searchValues, valueIndex } from './valueIndex'

describe('value index', () => {
  it('lists dates in date order, not by the day their label starts with', () => {
    const idx = valueIndex(['2027-02-24', '2026-12-30', '2027-01-27', '2026-12-26'], (v) => fmtDate(String(v)))
    expect(idx.map((e) => e.label)).toEqual(['26-Dec-2026', '30-Dec-2026', '27-Jan-2027', '24-Feb-2027'])
  })

  it('keeps the empty cells when (blank) is ticked and drops them when it is not, text and dates alike', () => {
    const cases: [FilterKind, unknown[]][] = [
      ['date', ['2026-12-26', null, '2027-01-27', undefined, '']],
      ['text', ['F1', null, 'F2', undefined, ' ']],
    ]
    for (const [kind, cells] of cases) {
      const entries = valueIndex(cells, String)
      expect(entries[0]).toMatchObject({ value: null, label: '(blank)', count: 3 })
      // the list's values as the funnel stores them (the blank as the empty string)
      const domain: Scalar[] = entries.map((e) => (e.value === null ? '' : e.value))
      const keeps = (ticked: string[]) => {
        const cond = listCond('field', domain, new Set(ticked))
        const pred = compileFilter({ join: 'and', items: cond ? [cond] : [] }, () => kind, '2026-12-13')
        return cells.filter((v) => pred(() => filterValue(v, kind)))
      }
      const filled = cells.filter((v) => typeof v === 'string' && v.trim() !== '')
      // (blank) alone: the empty cells
      expect(keeps([''])).toEqual(cells.filter((v) => !filled.includes(v)))
      // every value but (blank): the filled cells
      expect(keeps(filled.map(String))).toEqual(filled)
    }
  })

  it('reads an empty cell as the empty string in text and dates only, figures as they are', () => {
    expect(filterValue(null, 'number')).toBeNull()
    expect(filterValue(5, 'number')).toBe(5)
    expect(filterValue(null, 'text')).toBe('')
    expect(filterValue('NIFTY', 'text')).toBe('NIFTY')
  })

  it('lists every distinct value with its count, the blank first', () => {
    const idx = valueIndex(['B', 'a', 'B', null, '', 'A10', 'A2'], String)
    expect(idx.map((e) => [e.label, e.count])).toEqual([
      ['(blank)', 2],
      ['a', 1],
      ['A2', 1],
      ['A10', 1],
      ['B', 2],
    ])
  })

  it('keeps numbers in numeric order', () => {
    expect(valueIndex([10, 9, 100, 9], String).map((e) => e.value)).toEqual([9, 10, 100])
  })

  it('has no cap', () => {
    const idx = valueIndex(
      Array.from({ length: 30_000 }, (_, i) => `SYM${i}`),
      String,
    )
    expect(idx).toHaveLength(30_000)
    expect(searchValues(idx, 'sym29999').map((e) => e.label)).toEqual(['SYM29999'])
  })

  it('finds entries holding every word of the search in any order', () => {
    const idx = valueIndex(['NIFTY 26DEC2026 24000 CE', 'NIFTY 26DEC2026 24000 PE', 'BANKNIFTY FUT'], String)
    expect(searchValues(idx, 'ce nifty').map((e) => e.label)).toEqual(['NIFTY 26DEC2026 24000 CE'])
    expect(searchValues(idx, '  ')).toHaveLength(3)
    expect(searchValues(idx, 'bank fut')).toHaveLength(1)
  })

  it('searches the plain value too and ignores accents', () => {
    const idx = valueIndex([1250000, 'Café'], (v) => (typeof v === 'number' ? '12.50 L' : String(v)))
    expect(searchValues(idx, '1250000')).toHaveLength(1)
    expect(searchValues(idx, 'cafe')).toHaveLength(1)
  })

  it('keys the blank as the empty string', () => {
    expect(entryKey(null)).toBe('')
    expect(entryKey(5)).toBe('5')
  })
})
