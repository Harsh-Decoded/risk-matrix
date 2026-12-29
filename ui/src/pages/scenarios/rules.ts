// What positions come to in every scenario, and the worst of them. Pure.
import type { PositionRow } from '@/lib/live/rows'
import type { ScenarioGains } from '@/lib/server/types'
import { countsInWorstCase } from './lines'

/** `after`: the MTM of the day once the scenario has come true. `move`: only what the scenario brings. */
export type Basis = 'after' | 'move'

type Figure = number | null

export type ScenarioRow = PositionRow & {
  /** in rupees, one for each scenario; empty when the price, the volatility or the rate of the currency is missing */
  figures: readonly Figure[]
  isUnknown: boolean
  /** of the client in the underlying: the smallest sum among the scenarios that count */
  worstCase: Figure
  /** the place of that scenario among them all */
  worstOf: Figure
}

export type Choice = { basis: Basis; /** without contracts that expire today */ withoutExpiring: boolean }

export const underlyingOf = (r: PositionRow) => String(r.instrument?.underlying.id ?? '')
/** The worst case is one of the client in one underlying: other underlyings may move the other way. */
export const unitOf = (r: PositionRow) => `${r.client.code}|${underlyingOf(r)}`

export function scenarioRows(positions: readonly PositionRow[], gains: ScenarioGains, { basis, withoutExpiring }: Choice): ScenarioRow[] {
  const { scenarios, contracts, day } = gains
  const gainsOf = new Map(contracts.map((c) => [c.contract, c.gains]))
  const nothing = scenarios.map(() => null)
  const counting = scenarios.flatMap((s, i) => (countsInWorstCase(s) ? [i] : []))
  const sums = new Map<string, number[]>()

  const rows = positions.flatMap((r) => {
    if (!r.instrument || (withoutExpiring && r.instrument.expiry === day)) return []
    const figures = figuresOf(r, r.net === 0 ? nothing.map(() => 0) : gainsOf.get(r.instrument.id), basis) ?? nothing
    const isUnknown = figures === nothing
    if (!isUnknown) addTo(sums, unitOf(r), figures)
    return [{ row: r, figures, isUnknown }]
  })

  const worst = new Map([...sums].map(([unit, sum]) => [unit, worstAmong(sum, counting)]))
  return rows.map(({ row, figures, isUnknown }) => {
    const { of = null, sum = null } = worst.get(unitOf(row)) ?? {}
    return { ...row, figures, isUnknown, worstCase: sum, worstOf: of }
  })
}

function figuresOf(r: PositionRow, gains: readonly number[] | null | undefined, basis: Basis): number[] | null {
  const before = basis === 'after' ? r.dayMtm : 0
  return gains && before !== null ? gains.map((gain) => before + gain * r.net) : null
}

function addTo(sums: Map<string, number[]>, unit: string, figures: readonly Figure[]) {
  const sum = sums.get(unit)
  if (sum) figures.forEach((figure, i) => (sum[i] = (sum[i] ?? 0) + (figure ?? 0)))
  else sums.set(unit, figures.map((figure) => figure ?? 0))
}

function worstAmong(sum: readonly number[], counting: readonly number[]) {
  let of: Figure = null
  for (const i of counting) if (of === null || (sum[i] ?? 0) < (sum[of] ?? 0)) of = i
  return { of, sum: of === null ? null : (sum[of] ?? null) }
}
