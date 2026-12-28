import { describe, expect, it } from 'vitest'
import { nameTaken, nextLayoutName, sameName } from './layoutNames'

describe('layout names', () => {
  it('gives the next free Layout number, whatever the case or the gaps', () => {
    expect(nextLayoutName([])).toBe('Layout 1')
    expect(nextLayoutName(['Morning', 'layout 1 ', 'Layout 3'])).toBe('Layout 2')
  })

  it('counts names that read alike as the same', () => {
    expect(sameName(' Morning', 'morning ')).toBe(true)
    expect(sameName('Morning', 'Morning 2')).toBe(false)
  })

  const tabs = [
    { id: null, name: 'Built-in', own: true },
    { id: 7, name: 'Morning', own: true },
    { id: 8, name: 'EOD', own: true },
    { id: 9, name: 'Risk', own: false },
  ]

  it('refuses a name another layout of the user has, not its own name in another case', () => {
    expect(nameTaken(tabs, 8, 'morning')).toBe(true)
    expect(nameTaken(tabs, 7, 'MORNING')).toBe(false)
    expect(nameTaken(tabs, null, 'EOD')).toBe(true)
  })

  it('allows the name of a layout someone else shared, and the word Built-in', () => {
    expect(nameTaken(tabs, 7, 'Risk')).toBe(false)
    expect(nameTaken(tabs, 7, 'Built-in')).toBe(false)
  })
})
