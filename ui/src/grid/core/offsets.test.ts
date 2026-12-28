import { describe, expect, it } from 'vitest'
import { offsetsOf, prefixOffsets, uniformOffsets, windowOf } from './offsets'

describe('offsets', () => {
  it('places uniform items by multiplication', () => {
    const o = uniformOffsets(100, 22)
    expect(o.total).toBe(2200)
    expect(o.start(10)).toBe(220)
    expect(o.indexAt(0)).toBe(0)
    expect(o.indexAt(21.9)).toBe(0)
    expect(o.indexAt(22)).toBe(1)
    expect(o.indexAt(99999)).toBe(99)
  })

  it('finds the item under an offset in a list of mixed heights', () => {
    const o = prefixOffsets([22, 22, 30, 26, 22])
    expect(o.total).toBe(122)
    expect(o.start(3)).toBe(74)
    expect(o.size(2)).toBe(30)
    expect(o.indexAt(43.9)).toBe(1)
    expect(o.indexAt(44)).toBe(2)
    expect(o.indexAt(73.99)).toBe(2)
    expect(o.indexAt(74)).toBe(3)
    expect(o.indexAt(-5)).toBe(0)
    expect(o.indexAt(500)).toBe(4)
  })

  it('agrees with a linear scan on random heights', () => {
    let seed = 7
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647)
    const heights = Array.from({ length: 500 }, () => 10 + Math.floor(rnd() * 40))
    const o = prefixOffsets(heights)
    for (let k = 0; k < 300; k++) {
      const y = rnd() * o.total
      let acc = 0
      let want = 0
      for (let i = 0; i < heights.length; i++) {
        if (acc <= y) want = i
        acc += heights[i]!
      }
      expect(o.indexAt(y)).toBe(want)
    }
  })

  it('chooses the uniform layout only when every height is the same', () => {
    expect(offsetsOf([22, 22, 22]).total).toBe(66)
    expect(offsetsOf([22, 30]).start(1)).toBe(22)
    expect(offsetsOf([]).indexAt(10)).toBe(-1)
  })

  it('gives the window of items a viewport shows', () => {
    const o = uniformOffsets(1000, 20)
    expect(windowOf(o, 0, 100)).toEqual({ first: 0, last: 4 })
    expect(windowOf(o, 10, 100)).toEqual({ first: 0, last: 5 })
    expect(windowOf(o, 19_990, 100)).toEqual({ first: 999, last: 999 })
    expect(windowOf(uniformOffsets(0, 20), 0, 100)).toEqual({ first: 0, last: -1 })
  })
})
