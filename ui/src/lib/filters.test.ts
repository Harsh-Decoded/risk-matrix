import { describe as suite, expect, it } from 'vitest'
import {
  compileFilter,
  condProblem,
  describe,
  clearHeader,
  headerFilter,
  listCond,
  prune,
  removeAt,
  sanitizeFilter,
  setHeaderPart,
  tickedValues,
  type FilterKind,
  type Group,
} from './filters'

type Row = { client: string; segment: string; margin: number | null; expiry: string | null; breach: boolean }
const rows: Row[] = [
  { client: 'MNO001', segment: 'NSEFO', margin: 150_000, expiry: '2026-10-28', breach: false },
  { client: 'MNO002', segment: 'NSECM', margin: 250_000, expiry: null, breach: true },
  { client: 'ABC1305', segment: 'BSEFO', margin: 500_000, expiry: '2026-11-25', breach: false },
  { client: 'ABC1306', segment: 'NSEFO', margin: 90_000, expiry: '2026-10-21', breach: false },
  { client: 'ZZ', segment: 'MCX', margin: null, expiry: null, breach: false },
]
const KINDS: Record<string, FilterKind> = { client: 'text', segment: 'text', margin: 'number', expiry: 'date', breach: 'bool' }
const kindOf = (f: string) => KINDS[f]
const run = (g: Group) => {
  const p = compileFilter(g, kindOf, '2026-10-20')
  return rows.filter((r) => p((f) => r[f as keyof Row])).map((r) => r.client)
}

suite('filter evaluation', () => {
  it('acceptance example: margin > 100000 AND segment in (NSEFO, NSECM)', () => {
    expect(
      run({ join: 'and', items: [{ field: 'margin', op: 'gt', value: 100000 }, { field: 'segment', op: 'in', values: ['NSEFO', 'nsecm'] }] }),
    ).toEqual(['MNO001', 'MNO002'])
  })

  it('OR groups and nesting, Indian-grouped numbers', () => {
    expect(
      run({
        join: 'or',
        items: [
          { field: 'breach', op: 'is_true' },
          { join: 'and', items: [{ field: 'client', op: 'starts_with', value: 'abc' }, { field: 'margin', op: 'lt', value: '1,00,000' }] },
        ],
      }),
    ).toEqual(['MNO002', 'ABC1306'])
  })

  it('text, number, blank, not in, between', () => {
    expect(run({ join: 'and', items: [{ field: 'client', op: 'contains', value: 'o00' }] })).toEqual(['MNO001', 'MNO002'])
    expect(run({ join: 'and', items: [{ field: 'margin', op: 'blank' }] })).toEqual(['ZZ'])
    expect(run({ join: 'and', items: [{ field: 'margin', op: 'between', value: 200000, value2: 100000 }] })).toEqual(['MNO001'])
    expect(run({ join: 'and', items: [{ field: 'segment', op: 'not_in', values: ['NSEFO', 'NSECM'] }] })).toEqual(['ABC1305', 'ZZ'])
  })

  it('dates absolute and relative', () => {
    expect(run({ join: 'and', items: [{ field: 'expiry', op: 'before', value: '2026-10-28' }] })).toEqual(['ABC1306'])
    expect(run({ join: 'and', items: [{ field: 'expiry', op: 'relative', value: 7 }] })).toEqual(['ABC1306'])
    expect(run({ join: 'and', items: [{ field: 'expiry', op: 'relative', value: 8 }] })).toEqual(['MNO001', 'ABC1306'])
  })

  it('incomplete conditions never filter', () => {
    const g: Group = { join: 'and', items: [{ field: 'margin', op: 'gt', value: '' }, { field: 'segment', op: 'in', values: [] }] }
    expect(run(g)).toHaveLength(5)
    expect(prune(g, kindOf).items).toHaveLength(0)
    expect(condProblem({ field: 'margin', op: 'gt', value: 'abc' }, 'number')).toBe('enter a number')
    expect(condProblem({ field: 'client', op: 'gt', value: 1 }, 'text')).toMatch(/does not apply/)
  })
})

suite('words, header filters and sanitising', () => {
  it('describes conditions in plain words', () => {
    expect(describe({ field: 'margin', op: 'gt', value: 100000 }, () => 'Margin')).toBe('Margin greater than 1,00,000')
    expect(describe({ field: 's', op: 'in', values: ['A', 'B', 'C', 'D'] }, () => 'Segment')).toBe('Segment includes A, B, C +1')
    expect(describe({ join: 'or', items: [{ field: 'a', op: 'blank' }, { field: 'b', op: 'is_true' }] }, (f) => f)).toBe('(a is blank or b is yes)')
  })

  it('keeps a header filter as a condition and a value list per column', () => {
    let g: Group = { join: 'and', items: [] }
    g = setHeaderPart(g, 'mtm', 'cond', { field: 'mtm', op: 'gt', value: 0 })
    g = setHeaderPart(g, 'mtm', 'cond', { field: 'mtm', op: 'lt', value: 100 })
    g = setHeaderPart(g, 'mtm', 'list', { field: 'mtm', op: 'in', values: [5, 7] })
    expect(g.items).toHaveLength(2)
    expect(headerFilter(g, 'mtm')).toEqual({ cond: { field: 'mtm', op: 'lt', value: 100 }, list: { field: 'mtm', op: 'in', values: [5, 7] } })
    expect(setHeaderPart(g, 'mtm', 'list', null).items).toEqual([{ field: 'mtm', op: 'lt', value: 100 }])
    expect(clearHeader(g, 'mtm').items).toHaveLength(0)
    // an empty value list is incomplete: it filters nothing and is not shown as a filter
    expect(describe({ field: 's', op: 'in', values: [] }, () => 'Segment')).toBe('Segment: nothing ticked, not applied')
    // an OR root is kept whole under a new AND root
    const or: Group = { join: 'or', items: [{ field: 'a', op: 'blank' }, { field: 'b', op: 'blank' }] }
    expect(headerFilter(or, 'a')).toEqual({})
    expect(setHeaderPart(or, 'c', 'cond', { field: 'c', op: 'contains', value: 'x' })).toEqual({ join: 'and', items: [or, { field: 'c', op: 'contains', value: 'x' }] })
  })

  it('turns ticked values into the shorter list, none when all or none are ticked (nothing ticked keeps every row)', () => {
    const domain = ['A', 'B', 'C', 'D']
    expect(tickedValues(undefined, domain)).toEqual(new Set())
    expect(listCond('s', domain, new Set(domain))).toBeNull()
    expect(listCond('s', domain, new Set(['A']))).toEqual({ field: 's', op: 'in', values: ['A'] })
    expect(listCond('s', domain, new Set(['A', 'B', 'C']))).toEqual({ field: 's', op: 'not_in', values: ['D'] })
    expect(listCond('s', domain, new Set())).toBeNull()
    expect(tickedValues({ field: 's', op: 'not_in', values: ['D'] }, domain)).toEqual(new Set(['A', 'B', 'C']))
    expect(tickedValues({ field: 'n', op: 'in', values: [1] }, [1, 2])).toEqual(new Set(['1']))
    // a list on a date column is allowed (it runs in the browser)
    expect(condProblem({ field: 'expiry', op: 'in', values: ['2026-10-28'] }, 'date')).toBeNull()
    expect(removeAt({ join: 'and', items: [{ field: 'a', op: 'blank' }, { field: 'b', op: 'blank' }] }, 0).items).toEqual([{ field: 'b', op: 'blank' }])
  })

  it('drops malformed input', () => {
    expect(sanitizeFilter({ join: 'or', items: [{ field: 'a', op: 'bogus' }, { field: 'b', op: 'gt', value: 2 }, 7] })).toEqual({
      join: 'or',
      items: [{ field: 'b', op: 'gt', value: 2 }],
    })
    expect(sanitizeFilter(null)).toEqual({ join: 'and', items: [] })
  })
})
