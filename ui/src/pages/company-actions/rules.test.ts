import { describe, expect, it } from 'vitest'
import type { PositionRow } from '@/lib/live/rows'
import { companyActions } from '@/lib/server/samples.gen'
import type { ActionLine, ContractChange } from '@/lib/server/types'
import { effectOf, holdersOf, isIn, quantityInWords, reachInWords } from './rules'

const [bonus, dividend, demerger] = companyActions.actions as [ActionLine, ActionLine, ActionLine]
const [split] = companyActions.changes as [ContractChange, ContractChange]

describe('an action', () => {
  it('is coming on its own day and over on the next', () => {
    const { ex_date } = bonus
    expect([isIn('coming', bonus, ex_date), isIn('past', bonus, ex_date)]).toEqual([true, false])
    expect([isIn('coming', bonus, '2999-01-01'), isIn('past', bonus, '2999-01-01')]).toEqual([false, true])
  })

  it('that nobody can work out asks for a look', () => {
    expect([bonus, dividend, demerger].map((a) => effectOf(a).name)).toEqual(['Changes the share', 'Dividend', 'Look at it'])
  })
})

it('says how many a holder has now', () => {
  expect(quantityInWords(split)).toBe('100 for 50')
  expect(quantityInWords({ ...split, lot_after: split.lot_before })).toBeNull()
})

it('counts each client once for a share, and nobody who has sold everything', () => {
  const held = (client: string, id: number, underlying: number, net = 1) => ({ client: { code: client }, instrument: { id, underlying: { id: underlying } }, net }) as PositionRow
  const { ofUnderlying, ofContract } = holdersOf([held('C1', 1, 7), held('C1', 2, 7), held('C2', 1, 7, -5), held('C3', 1, 7, 0)])
  expect([ofUnderlying.get(7), ofContract.get(1), ofContract.get(2)]).toEqual([2, 2, 1])
})

it('warns when no list reaches today', () => {
  const reach = (day: string | null) => reachInWords({ ...companyActions, reach: day }, '2026-12-29')
  expect(reach('2026-12-29')).toBeNull()
  expect(reach('2026-12-28')).toMatch(/^The list ends on 28-Dec-2026/)
  expect(reach(null)).toMatch(/^No list/)
})
