// Rupees in the unit that the user has picked. The sign stands apart, so that a loss is never told by colour alone. Pure.
export type MoneyUnit = 'crore' | 'lakh' | 'rupee'
export const MONEY_UNITS: readonly { value: MoneyUnit; label: string }[] = [
  { value: 'crore', label: 'Crore' },
  { value: 'lakh', label: 'Lakh' },
  { value: 'rupee', label: 'Rupee' },
]
export const isMoneyUnit = (v: unknown): v is MoneyUnit => MONEY_UNITS.some((u) => u.value === v)

const SIZE = { crore: 1e7, lakh: 1e5, rupee: 1 } as const
const TAG = { crore: ' Cr', lakh: ' L', rupee: '' } as const
const grouped = (v: number, least: number, most: number) => v.toLocaleString('en-IN', { minimumFractionDigits: least, maximumFractionDigits: most })

export const signOf = (v: number) => (v > 0 ? '+' : v < 0 ? '−' : '')

/** Without a sign: 25,92,235 or 25.92 L or 0.26 Cr. */
export function sizeIn(unit: MoneyUnit, v: number): string {
  const decimals = unit === 'rupee' ? 0 : 2
  return grouped(Math.abs(v) / SIZE[unit], decimals, decimals) + TAG[unit]
}

/** With the sign of a gain or loss. What rounds to nothing has none. */
export function resultIn(unit: MoneyUnit, v: number): string {
  const whole = Math.round(v)
  return signOf(whole) + sizeIn(unit, whole)
}

/** For an axis, where there is little room: rupees take the unit that fits. */
export function shortResultIn(unit: MoneyUnit, v: number): string {
  if (v === 0) return '0'
  const size = Math.abs(v)
  const fitting = unit !== 'rupee' ? unit : size >= SIZE.crore ? 'crore' : size >= SIZE.lakh ? 'lakh' : 'rupee'
  return signOf(v) + grouped(size / SIZE[fitting], 0, fitting === 'rupee' ? 0 : 2) + TAG[fitting]
}
