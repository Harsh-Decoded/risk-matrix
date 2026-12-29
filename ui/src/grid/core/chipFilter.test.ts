import { describe, expect, it } from 'vitest'
import type { Group } from '@/lib/filters'
import { chipLabels } from './chipFilter'

describe('filter chips', () => {
  it('word the empty cells’ tick "(blank)", in groups too, and keep every item where it was', () => {
    const g: Group = {
      join: 'and',
      items: [
        { field: 'expiry', op: 'in', values: [''] },
        { field: 'mtm', op: 'gt', value: 5 },
        { join: 'or', items: [{ field: 'expiry', op: 'not_in', values: ['', '2026-12-26'] }] },
      ],
    }
    const labels = chipLabels(g, [], (f) => (f === 'expiry' ? 'Expiry' : 'MTM'), '', 100).map((c) => c.label)
    expect(labels).toEqual(['Expiry includes (blank)', 'MTM greater than 5', 'Expiry excludes (blank), 2026-12-26'])
  })
})

describe('a level table’s chips', () => {
  const name = (f: string) => (f === 'mtm' ? 'MTM' : f)
  it('name the table once per chip, also for a group of conditions, and number top / bottom N after them', () => {
    const g: Group = { join: 'and', items: [{ join: 'and', items: [{ field: 'mtm', op: 'gt', value: 0 }, { field: 'mtm', op: 'not_blank' }] }] }
    const out = chipLabels(g, [{ field: 'mtm', dir: 'top', n: 5 }], name, 'Family table: ', 100)
    expect(out.map((c) => c.index)).toEqual([0, 100])
    expect(out.map((c) => c.label.split('Family table: ').length - 1)).toEqual([1, 1])
    expect(out[0]!.label.startsWith('Family table: (')).toBe(true)
    expect(out[1]!.label).toBe('Family table: MTM, top 5')
  })

  it('say no table name for the rows’ own table', () => {
    expect(chipLabels({ join: 'and', items: [{ field: 'mtm', op: 'gt', value: 0 }] }, [], name, '', 100)).toEqual([{ index: 0, label: 'MTM greater than 0' }])
  })
})
