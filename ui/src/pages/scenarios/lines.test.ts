import { describe, expect, it } from 'vitest'
import { draftOf, lineOf, ownMoves, scenarioHeader, scenarioInWords } from './lines'

const crash = { name: 'Crash', price: '-10', volatility: '50', own: 'BANKNIFTY -8 0; NIFTY -5 10', counts: 'yes' }

describe('a scenario', () => {
  it('has its move beside its name', () => {
    expect(scenarioHeader(crash)).toBe('Crash (-10%)')
    expect(scenarioHeader({ name: 'Rise', price: '5' })).toBe('Rise (+5%)')
    expect(scenarioHeader({ name: 'Calm', price: '0', volatility: '-20' })).toBe('Calm (volatility -20%)')
    expect(scenarioHeader({ name: 'Nothing' })).toBe('Nothing (0%)')
  })
  it('is told with every move', () => {
    const words = 'Price -10%, volatility +50%; BANKNIFTY price -8%, volatility 0%; NIFTY price -5%, volatility +10%. It counts in the worst case.'
    expect(scenarioInWords(crash)).toBe(words)
  })
  it('comes out of the form as it went in', () => {
    expect(lineOf(draftOf(crash))).toEqual(crash)
    expect(ownMoves({})).toEqual([])
  })
  it('may be typed with signs, and without a move that stays zero', () => {
    const own = [{ symbol: 'GOLD', price: '+3 %', volatility: '' }, { symbol: '', price: '4', volatility: '' }]
    expect(lineOf({ name: ' Rise ', price: '+5%', volatility: '', counts: false, own })).toEqual({ name: 'Rise', price: '5', own: 'GOLD 3 0', counts: 'no' })
  })
})
