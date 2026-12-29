// Lines of limits as the form has them and as the server has them, and how much of its limits each client uses. Pure.
import { fmtInt } from '@/lib/format'
import type { ClientRow } from '@/lib/live/rows'
import type { LimitFields, LiveUsage } from '@/lib/server/types'
import { LIMITS } from '@/lib/server/words.gen'
import { limitedAmount, segmentName } from '@/lib/words'

export const EVERY_SEGMENT = 'All segments'

export type Scope = 'client' | 'broker_account' | 'everyone'
export const SCOPES: readonly { value: Scope; label: string }[] = [
  { value: 'client', label: 'One client' },
  { value: 'broker_account', label: 'Every client of a broker account' },
  { value: 'everyone', label: 'Every client' },
]

export const scopeOf = (line: LimitFields): Scope => (line.client ? 'client' : line.broker_account ? 'broker_account' : 'everyone')
export const codeOf = (line: LimitFields) => line.client ?? line.broker_account ?? null

/** Whom a line is for. There is one line for each. */
export const lineKey = (line: LimitFields) => [scopeOf(line), codeOf(line) ?? '', line.segment ?? ''].join(' ')

/** `C001, NSE F&O` */
export function whomInWords(line: LimitFields): string {
  const scope = scopeOf(line)
  const who = scope === 'everyone' ? 'every client' : scope === 'client' ? codeOf(line) : `broker account ${codeOf(line)}`
  return `${who}, ${line.segment ? segmentName(line.segment) : EVERY_SEGMENT.toLowerCase()}`
}

export function limitsInWords(line: LimitFields): string {
  const set = LIMITS.filter((l) => line[l.field]).map((l) => `${l.name} ${limitedAmount(l.code, Number(line[l.field]))}`)
  return `${set.join(', ')}. Warning from ${line.warn_percent} % of a limit.`
}

export type Draft = { scope: Scope; code: string; segment: string; amounts: Record<string, string> }

export const NEW_LINE: Draft = { scope: 'client', code: '', segment: '', amounts: { warn_percent: '80' } }

export function draftOf(line: LimitFields): Draft {
  const { client, broker_account, segment, ...amounts } = line
  return { scope: scopeOf(line), code: client ?? broker_account ?? '', segment: segment ?? '', amounts: amounts as Record<string, string> }
}

/** The limits that a line can set. */
export const limitsFor = (segment: string) => LIMITS.filter((l) => segment === '' || l.isForSegments)

/** People write amounts with commas. */
export const plainAmount = (typed: string) => typed.replaceAll(/[\s,₹]/g, '')

export function lineOf({ scope, code, segment, amounts }: Draft): LimitFields {
  const fields = ['warn_percent', ...limitsFor(segment).map((l) => l.field)]
  const line: LimitFields = {}
  if (scope !== 'everyone') line[scope] = code
  if (segment !== '') line.segment = segment
  for (const field of fields) {
    const amount = plainAmount(amounts[field] ?? '')
    if (amount !== '') line[field] = amount
  }
  return line
}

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
