// The desk's own rules as the form and the server have them, and in words. Pure.
import { fmtShort } from '@/lib/format'
import type { DeskLine } from '@/lib/server/types'
import { FIGURES } from '@/lib/server/words.gen'
import { capital, severityName } from '@/lib/words'

type FigureWords = (typeof FIGURES)[number]
const figures = new Map<string, FigureWords>(FIGURES.map((f) => [f.code, f]))
export const figureOf = (code: string | undefined) => figures.get(code ?? '')

/** `Gross exposure in one segment` */
export const figureName = (code: string | undefined) => capital(figureOf(code)?.name ?? code ?? '')
export const FIGURE_CHOICES = FIGURES.map((f) => ({ value: f.code, label: figureName(f.code) }))

/** There is one rule with each name, in small letters or capitals. */
export const ruleKey = (line: DeskLine) => (line.name ?? '').toLowerCase()
export const ruleName = (line: DeskLine) => `the rule ${line.name}`

const NUMBER = /-?\d[\d,]*(\.\d+)?/g
const COMPARISON = /^(<=|>=|<|>|=)\s*-?\d[\d,]*(\.\d+)?$/
const EXAMPLES = 'such as > 80, or >= 10 and < 20'
const UNITS = { percent: `In %, ${EXAMPLES}`, rupees: `In rupees, ${EXAMPLES}`, quantity: `A number, ${EXAMPLES}` }

function amount(unit: FigureWords['unit'], text: string): string {
  const number = Number(text.replaceAll(',', ''))
  const size = fmtShort(Math.abs(number))
  return `${number < 0 ? '-' : ''}${unit === 'rupees' ? '₹' : ''}${size}${unit === 'percent' ? ' %' : ''}`
}

/** A condition with its amounts written out, so that a zero too many is seen; as long as it is none, what to type. */
export function conditionInWords(figure: string | undefined, typed: string): string {
  const unit = figureOf(figure)?.unit ?? 'quantity'
  const isDone = typed.trim().split(/\s+(?:and|or)\s+/i).every((part) => COMPARISON.test(part))
  return isDone ? typed.trim().replaceAll(NUMBER, (number) => amount(unit, number)) : UNITS[unit]
}

const words = (codes: string | undefined) => (codes ?? '').split(' ').filter((code) => code !== '')

/** `C001, C002 and broker account A1` */
export function whomInWords(line: DeskLine): string {
  const all = [...words(line.clients), ...words(line.broker_accounts).map((code) => `broker account ${code}`)]
  return all.length < 2 ? (all[0] ?? 'every client') : `${all.slice(0, -1).join(', ')} and ${all.at(-1)}`
}

export function ruleInWords(line: DeskLine): string {
  const under = words(line.underlyings).join(', ')
  return `${severityName(line.severity ?? null)} for ${whomInWords(line)}: ${figureName(line.figure)} ${conditionInWords(line.figure, line.condition ?? '')}${under && `, only ${under}`}.`
}

const MANY = ['clients', 'broker_accounts', 'underlyings'] as const
type Many = (typeof MANY)[number]
export type Draft = Record<'name' | 'figure' | 'condition' | 'severity' | 'message', string> & Record<Many, string[]>

export const draftOf = (line: DeskLine): Draft => ({
  name: line.name ?? '',
  figure: line.figure ?? '',
  condition: line.condition ?? '',
  severity: line.severity ?? 'warning',
  message: line.message ?? '',
  clients: words(line.clients),
  broker_accounts: words(line.broker_accounts),
  underlyings: words(line.underlyings),
})

export function ruleOf(draft: Draft): DeskLine {
  const { clients, broker_accounts, underlyings, ...texts } = draft
  // the names of underlyings that were picked for another figure do not belong to this one
  const under = figureOf(draft.figure)?.isOfUnderlyings ? underlyings : []
  const line = { ...texts, clients: clients.join(' '), broker_accounts: broker_accounts.join(' '), underlyings: under.join(' ') }
  return Object.fromEntries(Object.entries(line).filter(([, text]) => text.trim() !== ''))
}
