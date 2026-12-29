import { describe, expect, it } from 'vitest'
import { resolveColumns } from '@/grid/core/columns'
import { aggregate, footerValues } from '@/grid/core/totals'
import type { ScenarioRow } from './rules'
import { analysisSchema } from './schema'

const row = (client: string, underlying: number, worstCase: number | null) => ({ client: { code: client }, instrument: { underlying: { id: underlying } }, worstCase, worstOf: null, figures: [] }) as unknown as ScenarioRow

describe('the columns of the analysis', () => {
  it('are one for each scenario, and keep their id with the name', () => {
    const columnsOf = (...names: string[]) => analysisSchema(names.map((name) => ({ name, price: '-10' }))).filter((c) => c.id.startsWith('scenario.'))
    expect(columnsOf('Large fall', 'Fall!', 'fall?').map((c) => [c.id, c.header])).toEqual([
      ['scenario.large_fall', 'Large fall (-10%)'],
      ['scenario.fall_', 'Fall! (-10%)'],
      ['scenario.fall_.2', 'fall? (-10%)'],
    ])
    expect(columnsOf('Fall!')[0]?.id).toBe('scenario.fall_')
  })
  it('count the worst case once for each client and underlying, however many positions it has', () => {
    const column = resolveColumns(analysisSchema([]), {}).find((c) => c.id === 'worst_case')!
    const rows = [row('C1', 7, -100), row('C1', 7, -100), row('C1', 8, -20), row('C2', 7, -3), row('C2', 9, null)]
    expect(aggregate(footerValues(rows, column, { entityKey: (r) => r.client.code }), 'sum')).toBe(-123)
  })
})
