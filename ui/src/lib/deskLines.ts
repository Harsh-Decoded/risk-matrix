// Lines that the desk enters, such as limits: fields with names, all of them texts, as in the desk's own lists. Here is
// what they have in common: whom a line is for, and its amounts. Pure.
import type { DeskLine } from './server/types'

export type Scope = 'client' | 'broker_account' | 'everyone'
export const SCOPES: readonly { value: Scope; label: string }[] = [
  { value: 'client', label: 'One client' },
  { value: 'broker_account', label: 'Every client of a broker account' },
  { value: 'everyone', label: 'Every client' },
]

/** Whom a line is for. `code` is empty for everyone, and until somebody is picked. */
export type Whom = { scope: Scope; code: string }

const scopeOf = (line: DeskLine): Scope => (line.client ? 'client' : line.broker_account ? 'broker_account' : 'everyone')
export const whomOf = (line: DeskLine): Whom => ({ scope: scopeOf(line), code: line.client ?? line.broker_account ?? '' })
export const whomFields = ({ scope, code }: Whom): DeskLine => (scope === 'everyone' ? {} : { [scope]: code })
export const hasNobody = ({ scope, code }: Whom) => scope !== 'everyone' && code === ''

/** `C001`, `broker account A1`, `every client` */
export function whomInWords(line: DeskLine): string {
  const { scope, code } = whomOf(line)
  return scope === 'everyone' ? 'every client' : scope === 'client' ? code : `broker account ${code}`
}

/** People write amounts with commas. */
export const plainAmount = (typed: string) => typed.replaceAll(/[\s,₹]/g, '')

/** What was typed into these fields. Those without anything are left out. */
export function amountFields(amounts: Partial<Record<string, string>>, fields: readonly string[]): DeskLine {
  const typed = fields.map((field) => [field, plainAmount(amounts[field] ?? '')] as const)
  return Object.fromEntries(typed.filter(([, amount]) => amount !== ''))
}

/** What a dialog says after somebody else was faster. `present` is the line as it is there now. */
export const overtakenBy = (present: DeskLine | null, noun: string, inWords: (line: DeskLine) => string) => ({
  title: `Somebody else ${present ? 'changed' : 'removed'} this ${noun} in the meantime`,
  text: `${present ? `It is now: ${inWords(present)} ` : ''}Save again to put yours in its place.`,
})
