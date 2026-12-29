// Lines of limits as the form has them and as the server has them, and how much of its limits each client uses. Pure.
import { amountFields, plainAmount, whomFields, whomInWords, whomOf, type Whom } from '@/lib/deskLines'
import { fmtInt } from '@/lib/format'
import type { ClientRow } from '@/lib/live/rows'
import type { DeskLine, LiveUsage } from '@/lib/server/types'
import { LIMITS } from '@/lib/server/words.gen'
import { limitedAmount, segmentName } from '@/lib/words'

export const EVERY_SEGMENT = 'All segments'

/** Whom a line is for. There is one line for each. */
export const lineKey = (line: DeskLine) => `${whomInWords(line)}, ${line.segment ?? ''}`

/** `the line for C001, NSE F&O` */
export const lineName = (line: DeskLine) => `the line for ${whomInWords(line)}, ${line.segment ? segmentName(line.segment) : EVERY_SEGMENT.toLowerCase()}`

export function limitsInWords(line: DeskLine): string {
  const set = LIMITS.filter((l) => line[l.field]).map((l) => `${l.name} ${limitedAmount(l.code, Number(line[l.field]))}`)
  return `${set.join(', ')}. Warning from ${line.warn_percent} % of a limit.`
}

export type Draft = { whom: Whom; segment: string; amounts: DeskLine }

export const NEW_LINE: Draft = { whom: { scope: 'client', code: '' }, segment: '', amounts: { warn_percent: '80' } }

export function draftOf(line: DeskLine): Draft {
  const { client: _, broker_account: __, segment = '', ...amounts } = line
  return { whom: whomOf(line), segment, amounts }
}

/** The limits that a line can set. */
export const limitsFor = (segment: string) => LIMITS.filter((l) => segment === '' || l.isForSegments)

export const lineOf = ({ whom, segment, amounts }: Draft): DeskLine => ({
  ...whomFields(whom),
  ...(segment === '' ? {} : { segment }),
  ...amountFields(amounts, ['warn_percent', ...limitsFor(segment).map((l) => l.field)]),
})

const UNITS = { percent: 'In % of the funds', rupees: 'In rupees', quantity: 'As the exchange counts: shares, lots on MCX' }

/** An amount as typed, so that a zero too many is seen; before that, what to type. */
export function amountInWords({ code, unit }: (typeof LIMITS)[number], typed: string): string {
  const amount = Number(plainAmount(typed))
  return typed.trim() === '' || Number.isNaN(amount) ? UNITS[unit] : limitedAmount(code, amount)
}

// ───────────────────────────── use of the limits ─────────────────────────────
export type UseRow = { key: string; client: ClientRow; usage: LiveUsage }

const known = new WeakMap<ClientRow, UseRow[]>()

/** One row for each limit of each client, always in the same order. Rows of a client that has not changed stay the same objects. */
export function usesOf(clients: readonly ClientRow[]): UseRow[] {
  return clients.flatMap((client) => {
    let rows = known.get(client)
    if (!rows) known.set(client, (rows = client.limits.map((usage, place) => ({ key: `${client.code} ${place}`, client, usage }))))
    return rows
  })
}

// ───────────────────────────── funds ─────────────────────────────
export const inRupees = (amount: string) => `₹${fmtInt(Number(amount))}`
