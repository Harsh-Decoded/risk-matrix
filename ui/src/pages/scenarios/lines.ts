// The desk's scenarios as the form and the server have them, and in words. Pure.
import type { DeskLine } from '@/lib/server/types'

/** There is one scenario with each name, in small letters or capitals. */
export const scenarioKey = (line: DeskLine) => (line.name ?? '').toLowerCase()
export const scenarioName = (line: DeskLine) => `the scenario ${line.name}`
export const countsInWorstCase = (line: DeskLine) => line.counts === 'yes'

/** `+5%`, `-10%`, `0%` */
export const percent = (typed: string | undefined) => {
  const number = Number(typed ?? '0')
  return `${number > 0 ? '+' : ''}${number}%`
}

/** The move stands beside the name, so that nobody has to look it up: `Fall (-5%)`. */
export function scenarioHeader({ name, price, volatility }: DeskLine): string {
  const movesOnlyVolatility = Number(price ?? '0') === 0 && Number(volatility ?? '0') !== 0
  return `${name} (${movesOnlyVolatility ? `volatility ${percent(volatility)}` : percent(price)})`
}

export type OwnMove = { symbol: string; price: string; volatility: string }

/** They travel in one field: `BANKNIFTY -8 0; NIFTY -5 10`. */
export function ownMoves(line: DeskLine): OwnMove[] {
  const each = (line.own ?? '').split(';').map((one) => one.trim().split(/\s+/))
  return each.filter(([symbol]) => symbol !== '').map(([symbol = '', price = '0', volatility = '0']) => ({ symbol, price, volatility }))
}

const move = (price: string | undefined, volatility: string | undefined) => `price ${percent(price)}, volatility ${percent(volatility)}`

/** `Price -10%, volatility 0%; BANKNIFTY price -8%, volatility 0%. It counts in the worst case.` */
export function scenarioInWords(line: DeskLine): string {
  const own = ownMoves(line).map((m) => `; ${m.symbol} ${move(m.price, m.volatility)}`)
  return `P${move(line.price, line.volatility).slice(1)}${own.join('')}. It ${countsInWorstCase(line) ? 'counts' : 'does not count'} in the worst case.`
}

export type Draft = { name: string; price: string; volatility: string; counts: boolean; own: OwnMove[] }

export const draftOf = (line: DeskLine | null): Draft => ({
  name: line?.name ?? '',
  price: line?.price ?? '',
  volatility: line?.volatility ?? '',
  counts: line === null || countsInWorstCase(line),
  own: line ? ownMoves(line) : [],
})

/** People write a plus and a percent sign too. */
const plain = (typed: string) => typed.replaceAll(/[\s+%]/g, '')

export function lineOf({ name, price, volatility, counts, own }: Draft): DeskLine {
  const moves = own.filter((m) => m.symbol !== '').map((m) => `${m.symbol} ${plain(m.price) || '0'} ${plain(m.volatility) || '0'}`)
  const line = { name: name.trim(), price: plain(price), volatility: plain(volatility), own: moves.join('; '), counts: counts ? 'yes' : 'no' }
  return Object.fromEntries(Object.entries(line).filter(([, text]) => text !== ''))
}
