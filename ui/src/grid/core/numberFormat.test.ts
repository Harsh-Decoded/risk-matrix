import { describe, expect, it } from 'vitest'
import { compileNumberFormat, DEFAULT_NUMBER_FORMAT, filterFormat, numberFormatter, shownFigure, type NumberFormat } from './numberFormat'

const f = (patch: Partial<NumberFormat>) => compileNumberFormat({ ...DEFAULT_NUMBER_FORMAT, ...patch })

describe('number formats', () => {
  it('groups digits the Indian way by default', () => {
    expect(f({})(1234567.891)).toBe('12,34,567.89')
    expect(f({ grouping: 'international' })(1234567.891)).toBe('1,234,567.89')
    expect(f({ grouping: 'none', decimals: 0 })(1234567.891)).toBe('1234568')
  })

  it('shows units by dividing, keeping the decimals asked for', () => {
    expect(f({ unit: 'lakhs' })(12_345_678)).toBe('123.46')
    expect(f({ unit: 'crores' })(12_345_678)).toBe('1.23')
    expect(f({ unit: 'thousands', decimals: 1 })(-12_345)).toBe('-12.3')
  })

  it('abbreviates to Cr, L and K in the short unit', () => {
    const s = f({ unit: 'short' })
    expect(s(123_456_789)).toBe('12.35 Cr')
    expect(s(456_000)).toBe('4.56 L')
    expect(s(-78_900)).toBe('-78.90 K')
    expect(s(950)).toBe('950.00')
  })

  it('reads a figure just under a step of the short unit as one of that step, once rounded', () => {
    const s = f({ unit: 'short' })
    expect([999.996, 99_999.6, 9_999_999, -99_999.6].map(s)).toEqual(['1.00 K', '1.00 L', '1.00 Cr', '-1.00 L'])
    expect([999.99, 99_990, 9_999_000].map(s)).toEqual(['999.99', '99.99 K', '99.99 L'])
    expect(f({ unit: 'short', decimals: 0 })(99_500)).toBe('1 L')
    const short = { unit: 'short', decimals: 2 } as const
    expect([999.996, 99_999.6, 9_999_999].map((v) => shownFigure(v, short))).toEqual([1_000, 100_000, 10_000_000])
  })

  it('writes negatives with a minus or in brackets, gains with an optional plus', () => {
    expect(f({ negative: 'brackets' })(-1250)).toBe('(1,250.00)')
    expect(f({ plus: true })(1250)).toBe('+1,250.00')
    expect(f({ plus: true })(-1250)).toBe('-1,250.00')
  })

  it('never shows a negative zero, and shows zero the way the format says', () => {
    expect(f({})(-0.001)).toBe('0.00')
    expect(f({ zero: 'dash' })(0.004)).toBe('—')
    expect(f({ zero: 'blank' })(0)).toBe('')
    expect(f({ plus: true })(0.001)).toBe('0.00')
  })

  it('reads a missing or non-finite figure as a blank', () => {
    const d = f({})
    expect(d(null)).toBe('—')
    expect(d(undefined)).toBe('—')
    expect(d(Number.NaN)).toBe('—')
    expect(d(Number.POSITIVE_INFINITY)).toBe('—')
  })

  it('takes a figure as far as it shows: what reads the same is the same', () => {
    const whole = { unit: 'rupees', decimals: 0 } as const
    expect(shownFigure(297954.2, whole)).toBe(shownFigure(297954.4, whole))
    expect(shownFigure(-883.6, whole)).toBe(-884)
    expect(shownFigure(297954.2, { unit: 'rupees', decimals: 2 })).toBeLessThan(shownFigure(297954.4, { unit: 'rupees', decimals: 2 }))
    const lakhs = { unit: 'lakhs', decimals: 2 } as const
    expect(shownFigure(1234567, lakhs)).toBe(shownFigure(1234999, lakhs))
    // growing past a step of the short unit (99.99 K to 1.00 L) is still a growth
    const short = { unit: 'short', decimals: 2 } as const
    expect(shownFigure(100010, short)).toBeGreaterThan(shownFigure(99990, short))
  })

  it('writes a column’s figures for its filter in rupees, the way they can be typed back', () => {
    const lakhs: NumberFormat = { ...DEFAULT_NUMBER_FORMAT, unit: 'lakhs', negative: 'brackets', plus: true, zero: 'dash' }
    const typed = numberFormatter(filterFormat(lakhs))
    expect([-1_234_567.891, 4_560_000, 0].map(typed)).toEqual(['-12,34,567.89', '45,60,000.00', '0.00'])
    expect(numberFormatter(filterFormat({ ...DEFAULT_NUMBER_FORMAT, decimals: 0, grouping: 'international', unit: 'crores' }))(-1_234_567.891)).toBe('-1,234,568')
  })

  it('clamps decimals and shares compiled formats', () => {
    expect(f({ decimals: 99 })(1)).toBe('1.00000000')
    expect(f({ decimals: -3 })(1.6)).toBe('2')
    expect(numberFormatter(DEFAULT_NUMBER_FORMAT)).toBe(numberFormatter({ ...DEFAULT_NUMBER_FORMAT }))
  })
})
