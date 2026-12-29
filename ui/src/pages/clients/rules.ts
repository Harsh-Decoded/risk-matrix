// The rules of the client list on the page, as pure functions.
import { fmtInt } from '@/lib/format'
import type { Tone } from '@/components/app/badges'
import type { AccountFields, ClientFields, ClientStatus, ListResult } from '@/lib/server/types'

export const STATUS: Record<ClientStatus, { name: string; tone: Tone }> = {
  open: { name: 'Open', tone: 'success' },
  pending: { name: 'Not named yet', tone: 'warning' },
  closed: { name: 'Closed', tone: 'neutral' },
}

/** A client that is only named by its trades becomes a real one when somebody saves it. */
export const NEW_CLIENT: ClientFields = { code: '', name: '', status: 'open', pan: null, broker_account: null, trade_ids: '' }
export const NEW_ACCOUNT: AccountFields = { code: '', name: '', pan: '', cross_margin: false }

/** Codes are compared as the server writes them. */
export const asCode = (typed: string) => typed.trim().toUpperCase()

/** A new client for a trade ID that no client has. Mostly the ID is the client's code, unless a client has this code. */
export const clientFor = (id: string, clients: readonly ClientFields[]): ClientFields => ({
  ...NEW_CLIENT,
  code: clients.some((c) => c.code === asCode(id)) ? '' : id,
  trade_ids: id,
})

/** The client with one more trade ID. */
export const withTradeId = (client: ClientFields, id: string): ClientFields => ({ ...client, trade_ids: `${client.trade_ids} ${id}`.trim() })

/**
 * The PAN as it goes to the server. The page has only the end of the old one, and it goes back as it came when nobody typed
 * a new one. A client of a broker account has none of its own.
 */
export const panToSend = (typed: string, was: string | null, brokerAccount: string | null) => (brokerAccount ? null : typed.trim() || was)

/** A list as text. Spreadsheets write it as UTF-8 or in the alphabet of Windows. */
export function textOf(bytes: ArrayBuffer): string {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  } catch {
    return new TextDecoder('windows-1252').decode(bytes)
  }
}

const SHOWN_CODES = 12

/** `3 new: C001, C002, C003`; of many only the first ones. */
export function codesInWords(codes: readonly string[], what: string): string {
  if (!codes.length) return `${fmtInt(0)} ${what}`
  const more = codes.length - SHOWN_CODES
  return `${fmtInt(codes.length)} ${what}: ${codes.slice(0, SHOWN_CODES).join(', ')}${more > 0 ? ` and ${fmtInt(more)} more` : ''}`
}

export const changesOf = (result: ListResult) => result.new.length + result.changed.length

/** `2 lines are left out, the first is line 3: The PAN is not valid.` */
export const refusedInWords = ({ reason, lines, first_line }: ListResult['refused'][number]) =>
  lines === 1 ? `Line ${fmtInt(first_line)} is left out: ${reason}` : `${fmtInt(lines)} lines are left out, the first is line ${fmtInt(first_line)}: ${reason}`

/** How many clients trade under each broker account, by its code. */
export function clientsByAccount(clients: readonly ClientFields[]): Map<string, number> {
  const count = new Map<string, number>()
  for (const { broker_account: code } of clients) if (code !== null) count.set(code, (count.get(code) ?? 0) + 1)
  return count
}
