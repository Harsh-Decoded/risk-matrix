import { describe, expect, it } from 'vitest'
import { domainOf, searchValues, selectShown } from './ValuePicker'

describe('value list of a header filter', () => {
  const domain = ['NSECM', 'NSEFO', 'BSEFO', '']

  it('searches the shown text, ignoring case; a blank reads "(blank)"', () => {
    expect(searchValues(domain, 'nse')).toEqual(['NSECM', 'NSEFO'])
    expect(searchValues(domain, '  ')).toEqual(domain)
    expect(searchValues(domain, 'blank')).toEqual([''])
    expect(searchValues([1200, -50], '-5')).toEqual([-50])
    // the search reads values as the column shows them
    expect(searchValues(['2026-10-26', '2026-11-03'], 'oct', (v) => (v === '2026-10-26' ? '26-Oct-2026' : '03-Nov-2026'))).toEqual(['2026-10-26'])
  })

  it('Select all ticks every shown value, or unticks them when all are ticked, leaving the rest alone', () => {
    expect(selectShown(['BSEFO'], ['NSECM', 'NSEFO'])).toEqual(['BSEFO', 'NSECM', 'NSEFO'])
    expect(selectShown(['BSEFO', 'NSECM', 'NSEFO'], ['NSECM', 'NSEFO'])).toEqual(['BSEFO'])
    expect(selectShown(['NSECM'], ['NSECM', 'NSEFO'])).toEqual(['NSECM', 'NSEFO'])
    expect(selectShown(['A'], [])).toEqual(['A'])
  })

  it('lists distinct values sorted, numbers by value', () => {
    expect(domainOf(['b', 'a', 'b', null, 3])).toEqual([3, 'a', 'b'])
    expect(domainOf([10, -2, 3])).toEqual([-2, 3, 10])
  })
})
