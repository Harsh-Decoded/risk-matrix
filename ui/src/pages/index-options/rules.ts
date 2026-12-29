// What everybody holds in index options against the limits, and the desk's own limits as the form and the server have
// them. Pure.
import { amountFields, plainAmount, whomFields, whomInWords, whomOf, type Whom } from '@/lib/deskLines'
import { fmtInt } from '@/lib/format'
import type { DeskLine, IndexPosition, IndexUse, Severity } from '@/lib/server/types'
import { INDEX_LIMITS } from '@/lib/server/words.gen'

// ───────────────────────────── positions ─────────────────────────────
export type Side = 'net_use' | 'long_use' | 'short_use'
export const SIDES: readonly { side: Side; name: string }[] = [
  { side: 'net_use', name: 'Net' },
  { side: 'long_use', name: 'Long' },
  { side: 'short_use', name: 'Short' },
]

const percent = (value: string, limit: string) => (Number(limit) === 0 ? null : (100 * Number(value)) / Number(limit))

/** In % of the limit during the day or of that for the end of the day, whichever is used more. */
export function shareOf(use: IndexUse | null): number | null {
  if (use === null) return null
  const shares = [percent(use.value, use.limit), percent(use.value_at_the_end, use.limit_at_the_end)].filter((s) => s !== null)
  return shares.length === 0 ? null : Math.max(...shares)
}

export type PositionRow = IndexPosition & {
  key: string
  /** of the side that uses its limit most */
  share: number | null
  /** the worst one */
  severity: Severity | null
}

const WORST_FIRST: readonly Severity[] = ['breach', 'warning']

export function rowsOf(positions: readonly IndexPosition[]): PositionRow[] {
  return positions.map((position) => {
    const uses = SIDES.map(({ side }) => position[side])
    const shares = uses.map(shareOf).filter((s) => s !== null)
    return {
      ...position,
      key: `${position.who} ${position.index}`,
      share: shares.length === 0 ? null : Math.max(...shares),
      severity: WORST_FIRST.find((s) => uses.some((use) => use?.severity === s)) ?? null,
    }
  })
}

// ───────────────────────────── limits ─────────────────────────────
const EVERY_INDEX = 'every index'

/** There is one line for each. */
export const lineKey = (line: DeskLine) => `${whomInWords(line)}, ${line.index ?? EVERY_INDEX}`
export const lineName = (line: DeskLine) => `the line for ${lineKey(line)}`

const crore = (amount: string) => `₹${fmtInt(Number(amount))} crore`

export function limitsInWords(line: DeskLine): string {
  const set = INDEX_LIMITS.filter((l) => line[l.field]).map((l) => `${l.name} ${crore(line[l.field]!)}`)
  return `${set.join(', ')}.`
}

export type Draft = { whom: Whom; index: string; amounts: DeskLine }

export const NEW_LINE: Draft = { whom: { scope: 'client', code: '' }, index: '', amounts: {} }

export function draftOf(line: DeskLine): Draft {
  const { client: _, broker_account: __, index = '', ...amounts } = line
  return { whom: whomOf(line), index, amounts }
}

export const lineOf = ({ whom, index, amounts }: Draft): DeskLine => ({
  ...whomFields(whom),
  ...(index === '' ? {} : { index }),
  ...amountFields(amounts, INDEX_LIMITS.map((l) => l.field)),
})

/** An amount as typed, so that a zero too many is seen; before that, what counts without it. */
export function amountInWords(most: string, typed: string): string {
  const amount = plainAmount(typed)
  return amount === '' || Number.isNaN(Number(amount)) ? `In crore. The exchanges allow ${crore(most)}` : crore(amount)
}
