import { describe, expect, it } from 'vitest'
import { stepTo } from './use-roving-list'

describe('arrow keys in a roving list', () => {
  it('moves one item and stops at the ends', () => {
    expect(stepTo('ArrowDown', 0, 3)).toBe(1)
    expect(stepTo('ArrowDown', 2, 3)).toBe(2)
    expect(stepTo('ArrowUp', 1, 3)).toBe(0)
    expect(stepTo('ArrowUp', 0, 3)).toBe(0)
  })

  it('jumps to the first and last item', () => {
    expect(stepTo('Home', 2, 3)).toBe(0)
    expect(stepTo('End', 0, 3)).toBe(2)
  })

  it('leaves every other key alone (Space ticks, letters jump by name)', () => {
    expect(stepTo(' ', 1, 3)).toBeNull()
    expect(stepTo('a', 1, 3)).toBeNull()
    expect(stepTo('ArrowRight', 1, 3)).toBeNull()
  })
})
