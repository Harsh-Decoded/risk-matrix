// Users and roles: the pure rules of the page. The state of a user in words, the password rule (the server has the same
// one; here it speaks before anything is sent), a pasted list of client codes, and the lines of the tab Client codes.
import type { Tone } from '@/components/app/badges'
import { fmtInt } from '@/lib/format'
import type { ClientName, RoleLine, UserLine } from '@/lib/server/types'

export type UserState = 'active' | 'locked' | 'disabled'

/** Disabled wins over locked: a disabled user cannot sign in either way. */
export function userState(user: Pick<UserLine, 'is_disabled' | 'locked_until'>, now: number = Date.now()): UserState {
  if (user.is_disabled) return 'disabled'
  return user.locked_until && Date.parse(user.locked_until) > now ? 'locked' : 'active'
}

export const STATE_LABEL: Record<UserState, string> = { active: 'Active', locked: 'Locked', disabled: 'Disabled' }
export const STATE_TONE: Record<UserState, Tone> = { active: 'success', locked: 'warning', disabled: 'neutral' }

/** A role that is not in the list (yet) counts as one that sees only given clients. */
export const seesAllClients = (role: string, roles: readonly RoleLine[]) => roles.some((r) => r.code === role && r.sees_all_clients)

/** The column Clients: "All", or how many were given. A user who needs clients and has none sees nothing, so it is marked. */
export function clientsShown(user: Pick<UserLine, 'role' | 'clients'>, roles: readonly RoleLine[]): { value: number | null; text: string; isEmpty: boolean } {
  if (seesAllClients(user.role, roles)) return { value: null, text: 'All', isEmpty: false }
  return { value: user.clients, text: fmtInt(user.clients), isEmpty: user.clients === 0 }
}

export const PASSWORD_HINT = 'At least 8 characters, and three of these: small letters, capitals, digits, other characters'

/** What is wrong with a new password, or null. */
export function passwordProblem(password: string): string | null {
  const length = [...password].length
  if (length < 8) return 'A password has at least 8 characters'
  if (length > 256) return 'A password has at most 256 characters'
  const kinds = [/\p{Lowercase}/u, /\p{Uppercase}/u, /[0-9]/, /[^\p{Alphabetic}\p{Number}]/u].filter((kind) => kind.test(password)).length
  return kinds < 3 ? 'A password needs three of these: small letters, capitals, digits, other characters' : null
}

export type PasswordProblems = { password: string | null; again: string | null }

/** The same for a password typed twice. */
export function passwordProblems(password: string, again: string): PasswordProblems {
  return { password: passwordProblem(password), again: again === password ? null : 'The two passwords differ' }
}

/** The most clients one user can be given. */
export const MAX_CODES = 5_000

/** A pasted list: split at commas, semicolons, blanks and new lines, in capitals, each code once. */
export function parseCodes(text: string): string[] {
  const codes = text.split(/[\s,;]+/).map((code) => code.toUpperCase())
  return [...new Set(codes)].filter(Boolean)
}

/** One line of the tab Client codes. `name` is null when the client list does not have the code. */
export type CodeLine = { code: string; name: string | null; ticked: boolean }

/**
 * The clients of the list, then the ticked codes it does not have; narrowed to what was searched (code or name) and, if
 * asked, to the ticked ones; `limit` lines at most. `matches` counts them before the limit.
 */
export function codeLines(
  clients: readonly ClientName[],
  ticked: ReadonlySet<string>,
  search: string,
  tickedOnly: boolean,
  limit: number,
): { lines: CodeLine[]; matches: number } {
  const all: CodeLine[] = clients.map(({ code, name }) => ({ code, name, ticked: ticked.has(code) }))
  for (const code of unknownCodes(ticked, clients)) all.push({ code, name: null, ticked: true })
  const wanted = search.trim().toLowerCase()
  const fits = (line: CodeLine) => line.code.toLowerCase().includes(wanted) || !!line.name?.toLowerCase().includes(wanted)
  const shown = all.filter((line) => (line.ticked || !tickedOnly) && fits(line))
  return { lines: shown.slice(0, limit), matches: shown.length }
}

/** The codes that the client list does not have, sorted. */
export function unknownCodes(codes: Iterable<string>, clients: readonly ClientName[]): string[] {
  const known = new Set(clients.map((client) => client.code))
  return [...codes].filter((code) => !known.has(code)).sort()
}

export const sameCodes = (a: ReadonlySet<string>, b: readonly string[]) => a.size === b.length && b.every((code) => a.has(code))

export const inCodes = (n: number) => `${fmtInt(n)} client ${n === 1 ? 'code' : 'codes'}`
