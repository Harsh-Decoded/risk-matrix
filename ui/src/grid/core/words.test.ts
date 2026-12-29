import { describe, expect, it } from 'vitest'
import { countOf, groupsOf, inLine, pluralOf, singular } from './words'

describe('count words', () => {
  it('says one of a plural in the singular', () => {
    expect(countOf(1, 'positions')).toBe('1 position')
    expect(countOf(549, 'positions')).toBe('549 positions')
    expect(countOf(123456, 'rows')).toBe('1,23,456 rows')
    expect(singular('family groups')).toBe('family group')
    expect(singular('class')).toBe('class')
  })

  it('says several of a level in the plural', () => {
    expect(['Client', 'Family', 'Branch', 'Day', 'Status', 'Series'].map(pluralOf)).toEqual(['Clients', 'Families', 'Branches', 'Days', 'Statuses', 'Series'])
    expect(groupsOf(13, 'Family')).toBe('13 families')
    expect(groupsOf(1, 'Family')).toBe('1 family')
    expect(groupsOf(2, 'Underlying')).toBe('2 underlyings')
  })

  it('keeps names in capitals as they are inside a line', () => {
    expect(inLine('PAN or account')).toBe('PAN or account')
    expect(inLine('NSE F&O Margin')).toBe('NSE F&O margin')
    expect(groupsOf(3, 'Broker account')).toBe('3 broker accounts')
  })
})
