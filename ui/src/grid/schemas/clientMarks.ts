// What the risk desk has to notice about a client, in words, the worst first.
import { fmtInt } from '@/lib/format'
import type { ClientRow, PositionRow } from '@/lib/live/rows'
import type { LiveUsage } from '@/lib/server/types'
import { limitedAmount, limitName } from '@/lib/words'
import type { RowMark } from '../core/rowMark'

export type Concerns = {
  /** a limit is breached, or the margin is more than the funds */
  breaches: string[]
  /** close to a limit */
  warnings: string[]
  /** why the client's figures are not the whole truth */
  gaps: string[]
}

export function usageInWords({ limited, about, figure, limit }: LiveUsage): string {
  const where = about ? `, ${about}` : ''
  const used = figure === null ? 'cannot be said without funds' : limitedAmount(limited, figure)
  return `${limitName(limited)}${where}: ${used}, the limit is ${limitedAmount(limited, limit)}`
}

export function concernsOf(client: ClientRow): Concerns {
  const { limits, available, margin, inDoubt } = client
  const of = (severity: string) => limits.filter((l) => l.severity === severity).map(usageInWords)
  const breaches = of('breach')
  if (available !== null && available < 0) breaches.push(`The margin is ₹${fmtInt(Math.round(-available))} more than the funds`)
  const gaps: string[] = []
  if (client.isPending) gaps.push('The client list does not have this code')
  if (!client.isComplete) gaps.push('Some positions are missing')
  if (inDoubt > 0) gaps.push(inDoubt === 1 ? 'One position has no price or currency rate' : `${fmtInt(inDoubt)} positions have no price or currency rate`)
  if (margin && !margin.isComplete) gaps.push(...(margin.missing.length > 0 ? margin.missing : ['The margin is not complete']))
  return { breaches, warnings: of('warning'), gaps }
}

const BREACH = { id: 'breach', label: 'In breach' }
const WARNING = { id: 'warning', label: 'Close to a limit' }
const GAP = { id: 'gap', label: 'Not complete' }
export const CLIENT_MARKS = [BREACH, WARNING, GAP]

const known = new WeakMap<ClientRow, RowMark | null>()

/** The mark on every row of the client. */
export function clientMark(client: ClientRow): RowMark | undefined {
  let mark = known.get(client)
  if (mark === undefined) known.set(client, (mark = markOf(concernsOf(client))))
  return mark ?? undefined
}

function markOf({ breaches, warnings, gaps }: Concerns): RowMark | null {
  const reason = [...breaches, ...warnings, ...gaps].join('. ')
  if (!reason) return null
  if (breaches.length > 0) return { kind: BREACH.id, tone: 'breach', reason }
  return { kind: warnings.length > 0 ? WARNING.id : GAP.id, tone: 'warn', reason }
}

const NO_PRICE: RowMark = { kind: GAP.id, tone: 'warn', reason: 'This position has no price or currency rate' }

/** Every position of a client has the client's mark. */
export const positionMark = (r: PositionRow): RowMark | undefined => clientMark(r.client) ?? (r.isInDoubt ? NO_PRICE : undefined)

export const isInBreach = (client: ClientRow) => clientMark(client)?.kind === BREACH.id
