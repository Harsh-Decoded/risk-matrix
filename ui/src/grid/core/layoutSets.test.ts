import { describe, expect, it } from 'vitest'
import { emptySet, nameNow, pickedLayouts, readSet, setGrids, withPicked } from './layoutSets'

describe('layout sets', () => {
  const set = readSet({
    v: 1,
    picks: {
      'positions.portfolio': { id: 7, name: 'Morning', title: 'Client portfolio' },
      'positions.rows': { id: null, name: 'Built-in', title: 'All positions' },
      bad: { id: 'x', name: 3 },
    },
  })

  it('reads a stored set, leaving out what is malformed', () => {
    expect(Object.keys(set.picks)).toEqual(['positions.portfolio', 'positions.rows'])
    expect(readSet('nope')).toEqual(emptySet())
  })

  it('takes from the preferences only the tabs picked by hand (older preferences count a named tab as picked)', () => {
    const picked = pickedLayouts({
      'tabs.positions.portfolio': { active: 9, order: [7, 9], picked: true, name: 'EOD', title: 'Client portfolio' },
      'tabs.positions.rows': { active: 4, order: [], picked: false },
      'tabs.old': { active: 3, order: [] },
      'grid.look': { effect: 'flash' },
    })
    expect([...picked.keys()]).toEqual(['positions.portfolio', 'old'])
    expect(picked.get('positions.portfolio')).toEqual({ id: 9, name: 'EOD', title: 'Client portfolio' })
  })

  it('lists every grid of the set and of the hand picks, marking those that differ', () => {
    const picked = new Map([
      ['positions.portfolio', { id: 9, name: 'EOD', title: 'Client portfolio' }],
      ['scenario', { id: 2, name: 'Risk', title: 'Scenario analysis' }],
    ])
    expect(setGrids(set, picked).map((g) => [g.title, g.changed])).toEqual([
      ['All positions', false],
      ['Client portfolio', true],
      ['Scenario analysis', true],
    ])
    expect(setGrids(set, new Map([['positions.portfolio', { id: 7, name: 'Morning', title: 'Client portfolio' }]]))[1]?.changed).toBe(false)
  })

  it("names a pick as its layout is called now, not as it was when the set was saved", () => {
    const pick = { id: 7, name: 'Morning', title: 'Client portfolio' }
    expect(nameNow(pick, [{ id: 7, name: 'Morning view' }])).toBe('Morning view')
    expect(nameNow(pick, undefined)).toBe('Morning')
    expect(nameNow(pick, [{ id: 8, name: 'EOD' }])).toBeNull()
    expect(nameNow({ id: null, name: 'Built-in', title: 'All positions' }, [])).toBe('Built-in')
  })

  it('records the hand picks into the set, keeping the grids the set decides', () => {
    const next = withPicked(set, new Map([['positions.portfolio', { id: 9, name: 'EOD', title: 'Client portfolio' }]]))
    expect(next.picks['positions.portfolio']?.id).toBe(9)
    expect(next.picks['positions.rows']?.id).toBeNull()
  })
})
