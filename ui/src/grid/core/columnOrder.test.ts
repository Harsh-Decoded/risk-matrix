import { describe, expect, it } from 'vitest'
import { ordered } from './columnOrder'
import type { GridColumn } from './gridColumn'

const schema: GridColumn<object>[] = [
  { id: 'a', header: 'A', width: 50 },
  { id: 'b', header: 'B' },
  { id: 'tick', header: '', locked: 'start' },
  { id: 'c', header: 'C' },
]

describe('the first look of a table', () => {
  it('shows the listed columns in their order and hides the others', () => {
    const out = ordered(schema, [['c', 90], ['a'], ['b', 70, false]])
    expect(out.map((c) => [c.id, c.width, !!c.defaultHidden])).toEqual([
      ['c', 90, false],
      ['a', 50, false],
      ['b', 70, true],
      ['tick', undefined, false],
    ])
  })
  it('refuses a column that does not exist or comes twice', () => {
    expect(() => ordered(schema, [['x']])).toThrow('x')
    expect(() => ordered(schema, [['a'], ['a']])).toThrow('a')
  })
})
