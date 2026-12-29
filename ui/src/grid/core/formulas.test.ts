import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { resolveColumns } from './columns'
import { checkFormula, formulaColumns, readFormulas } from './formulas'
import { groupBasis, groupRows } from './groupRows'
import { aggregate, footerValues } from './totals'

type R = { client: string; mtm: number; margin: number; theta: number }
const rows: R[] = [
  { client: 'C1', mtm: 100, margin: 1000, theta: 4 },
  { client: 'C1', mtm: 50, margin: 500, theta: 6 },
  { client: 'C2', mtm: -20, margin: 400, theta: 1 },
]
const schema: GridColumn<R>[] = [
  { id: 'client', header: 'Client', value: (r) => r.client },
  { id: 'mtm', header: 'MTM', kind: 'number', value: (r) => r.mtm },
  { id: 'margin', header: 'Margin', kind: 'number', value: (r) => r.margin },
  { id: 'theta', header: 'Theta', kind: 'number', value: (r) => r.theta },
]

describe('formula columns', () => {
  it('works a formula out from the row, finding columns by id or caption', () => {
    const [pct, twice] = formulaColumns(
      [
        { id: 'f_pct', caption: 'MTM to margin', expr: '[MTM] * 100 / [margin]' },
        { id: 'f_theta', caption: 'Theta x 2', expr: '[Theta] * 2' },
      ],
      schema,
    )
    expect(rows.map((r) => pct!.value!(r))).toEqual([10, 10, -5])
    expect(twice!.value!(rows[0]!)).toBe(8)
    expect(pct!.kind).toBe('number')
  })

  it('lets a formula use the formulas before it, and shows blanks for one that does not compile', () => {
    const [a, b, bad] = formulaColumns(
      [
        { id: 'f_a', caption: 'Double', expr: '[MTM] * 2' },
        { id: 'f_b', caption: 'Quad', expr: '[Double] * 2' },
        { id: 'f_bad', caption: 'Broken', expr: '[MTM] *' },
      ],
      schema,
    )
    expect(a!.value!(rows[0]!)).toBe(200)
    expect(b!.value!(rows[0]!)).toBe(400)
    expect(bad!.value!(rows[0]!)).toBeNull()
  })

  it('totals a group by its rows, or works the formula again over the group’s totals', () => {
    const [sum, ratio] = formulaColumns(
      [
        { id: 'f_sum', caption: 'Pct each', expr: '[MTM] * 100 / [Margin]' },
        { id: 'f_ratio', caption: 'Pct of totals', expr: '[MTM] * 100 / [Margin]', rollup: 'totals' },
      ],
      schema,
    )
    const sumCols = [schema[1]!, schema[2]!, sum!, ratio!]
    const [c1] = groupRows(rows, schema[0]!, [], groupBasis(sumCols, undefined))
    // the rows' percentages added up, and the percentage of the group's own totals
    expect(c1!.sums.f_sum).toBe(20)
    expect(c1!.sums.f_ratio).toBe(10)
  })

  it('works a ratio out of the totals line too', () => {
    const [ratio] = formulaColumns([{ id: 'f_ratio', caption: 'Theta to margin', expr: '[Theta] * 100 / [Margin]', rollup: 'totals' }], schema)
    const cols = resolveColumns([...schema, ratio!], {})
    const grand = Object.fromEntries(cols.filter((c) => c.adds).map((c) => [c.id, aggregate(footerValues(rows, c, {}), 'sum')!]))
    expect(ratio!.totalsOf!(grand)).toBeCloseTo(1100 / 1900)
  })

  it('reads stored formulas, dropping what is malformed or repeated, and any look (the column’s format holds it)', () => {
    expect(
      readFormulas([
        { id: 'f1', caption: 'A', expr: '[MTM]', decimals: 9, colour: 'pnl', rollup: 'totals' },
        { id: 'f1', caption: 'again', expr: '1' },
        { id: 3, caption: 'x', expr: '1' },
      ]),
    ).toEqual([{ id: 'f1', caption: 'A', expr: '[MTM]', rollup: 'totals' }])
    expect(readFormulas('nope')).toEqual([])
  })

  it('checks an expression: the columns it uses, or what is wrong and where', () => {
    expect(checkFormula('[MTM] * 100 / [margin]', schema)).toEqual({ ok: true, refs: ['MTM', 'margin'] })
    expect(checkFormula('[MTM] / [Nope]', schema)).toEqual({ ok: false, message: 'no column is called [Nope]', pos: 8 })
    expect(checkFormula('[MTM] *', schema).ok).toBe(false)
    // a formula above may be used by its caption
    expect(checkFormula('[Double] + 1', [...schema, { id: 'f_a', header: 'Double' }]).ok).toBe(true)
  })
})
