import { describe, expect, it } from 'vitest'
import { barStyle, blankCond, compileRules, rangeOf, sanitizeFormat, sanitizeRules, scaleStyle, type StyleRule } from './styles'

describe('column formats and style rules', () => {
  it('keeps only what a format can hold', () => {
    expect(sanitizeFormat({ decimals: 12.7, unit: 'lakhs', colour: 'pnl', bar: 'gain', values: { BUY: 'gain', SELL: 'nope' }, junk: 1 })).toEqual({
      decimals: 8,
      unit: 'lakhs',
      colour: 'pnl',
      bar: 'gain',
      values: { BUY: 'gain' },
    })
    expect(sanitizeFormat({ unit: 'miles' })).toBeUndefined()
    expect(sanitizeFormat(null)).toBeUndefined()
  })

  it('keeps how a column shows its changes, only in the colours offered', () => {
    expect(sanitizeFormat({ changes: { effect: 'stay', up: 'info', down: 'chart-2', strength: 'strong' } })).toEqual({ changes: { effect: 'stay', up: 'info' } })
    expect(sanitizeFormat({ changes: { effect: 'blink', up: 'muted' } })).toBeUndefined()
  })

  it('keeps rules on known columns that set a look', () => {
    const known = (id: string) => id === 'mtm' || id === 'status'
    const rules = sanitizeRules(
      [
        { id: 'a', column: 'mtm', when: { field: 'mtm', op: 'lt', value: -100000 }, ground: 'loss', bold: true },
        { id: 'b', column: '*', when: { field: 'status', op: 'equals', value: 'Breach' }, ground: 'loss' },
        { id: 'c', column: 'gone', when: { field: 'mtm', op: 'lt', value: 0 }, text: 'loss' },
        { id: 'd', column: 'mtm', when: { field: 'mtm', op: 'lt', value: 0 } },
      ],
      known,
    )
    expect(rules.map((r) => r.id)).toEqual(['a', 'b'])
  })

  it('tests a rule against a row', () => {
    const [rule] = compileRules([{ id: 'a', column: 'mtm', when: { field: 'mtm', op: 'lt', value: -100 }, text: 'loss' }], () => 'number', '2026-12-11')
    expect(rule!.test((f) => (f === 'mtm' ? -250 : null))).toBe(true)
    expect(rule!.test((f) => (f === 'mtm' ? 5 : null))).toBe(false)
  })

  it('leaves out a rule whose condition is incomplete or wrong for its column, so it styles no row', () => {
    const rule = (when: StyleRule['when']): StyleRule => ({ id: 'a', column: '*', when, ground: 'loss' })
    const compiled = compileRules(
      [
        rule({ field: 'mtm', op: 'between', value: '-50000', value2: '' }),
        rule({ field: 'mtm', op: 'lt', value: '-1L' }),
        rule({ field: 'mtm', op: 'contains', value: 'x' }),
        rule({ field: 'gone', op: 'lt', value: 0 }),
        rule({ field: 'mtm', op: 'lt', value: '-1,00,000' }),
      ],
      (f) => (f === 'mtm' ? 'number' : undefined),
      '2026-12-11',
    )
    expect(compiled).toHaveLength(1)
    expect([123, 5_000_000, -200_000].map((v) => compiled[0]!.test(() => v))).toEqual([false, false, true])
  })

  it('tells a new rule with nothing typed from one half written', () => {
    expect(blankCond({ field: 'mtm', op: 'lt', value: '' })).toBe(true)
    expect(blankCond({ field: 'mtm', op: 'between', value: '', value2: '' })).toBe(true)
    expect(blankCond({ field: 'mtm', op: 'between', value: '', value2: '5' })).toBe(false)
    expect(blankCond({ field: 'mtm', op: 'lt', value: '-1L' })).toBe(false)
    expect(blankCond({ field: 'mtm', op: 'blank' })).toBe(false)
    expect(blankCond({ field: 'mtm', op: 'in', values: [] })).toBe(true)
  })

  it('keeps a stored rule only when its condition has the filter’s shape: a known operator, plain operands', () => {
    const known = (id: string) => id === 'mtm'
    const rules = sanitizeRules(
      [
        { id: 'a', column: 'mtm', when: { field: 'mtm', op: 'lt', value: {} }, ground: 'loss' },
        { id: 'b', column: 'mtm', when: { field: 'mtm', op: 'in', values: 'abc' }, ground: 'loss' },
        { id: 'c', column: 'mtm', when: { field: 'mtm', op: 'zzz', value: 1 }, ground: 'loss' },
        { id: 'd', column: 'mtm', when: { join: 'and', items: [] }, ground: 'loss' },
        { id: 'e', column: 'mtm', when: { field: 'mtm', op: 'in', values: [1, {}, '2'] }, ground: 'loss' },
      ],
      known,
    )
    expect(rules.map((r) => [r.id, r.when])).toEqual([
      ['a', { field: 'mtm', op: 'lt' }],
      ['b', { field: 'mtm', op: 'in' }],
      ['e', { field: 'mtm', op: 'in', values: [1, '2'] }],
    ])
    // what is left of a malformed condition compiles without throwing, and styles nothing
    expect(compileRules(rules, () => 'number', '2026-12-11').map((r) => r.id)).toEqual(['e'])
  })

  it('measures bars and scales against the column’s span', () => {
    const range = rangeOf([10, -40, 'x', 20])
    expect(range).toEqual({ min: -40, max: 20, abs: 40 })
    expect(barStyle('gain', 20, range)?.backgroundImage).toContain('50.0%')
    expect(barStyle('gain', 'x', range)).toBeUndefined()
    expect(scaleStyle('gain-loss', -40, range)?.backgroundColor).toContain('var(--destructive) 32%')
    expect(scaleStyle('gain-loss', 0, range)).toBeUndefined()
    expect(scaleStyle('heat', 20, range)?.backgroundColor).toContain('var(--destructive) 100%')
    expect(rangeOf([])).toBeNull()
  })
})
