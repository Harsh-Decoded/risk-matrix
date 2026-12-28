import { describe, expect, it } from 'vitest'
import { diffFields, words } from './values'

const fields = (v: Parameters<typeof diffFields>[1]) => diffFields(null, v).map((f) => [f.field, f.after])

describe('values in words', () => {
  it('writes names in words', () => {
    expect(words('last_trade_at')).toBe('Last trade at')
    expect(words('session.closes')).toBe('Session closes')
  })
  it('names every field, also inside records and lists', () => {
    expect(fields({ retry: { every_min: 10 }, segments: ['NSECM', 'NSEFO'], files: [{ name: 'a' }, { name: 'b' }], on: true, note: null, none: [] })).toEqual([
      ['Retry / Every min', '10'],
      ['Segments', 'NSECM, NSEFO'],
      ['Files / 1 / Name', 'a'],
      ['Files / 2 / Name', 'b'],
      ['On', 'Yes'],
      ['Note', 'Not set'],
      ['None', 'None'],
    ])
    expect(fields(15)).toEqual([['Value', '15']])
    expect(fields(null)).toEqual([])
  })
  it('compares field by field', () => {
    expect(diffFields({ version: 3, on: true }, { version: 4, on: true, note: 'why' })).toEqual([
      { path: 'version', field: 'Version', before: '3', after: '4', changed: true },
      { path: 'on', field: 'On', before: 'Yes', after: 'Yes', changed: false },
      { path: 'note', field: 'Note', before: null, after: 'why', changed: true },
    ])
  })
})
