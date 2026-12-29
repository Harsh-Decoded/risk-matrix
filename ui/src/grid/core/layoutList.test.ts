import { describe, expect, it } from 'vitest'
import type { Layout, Layouts } from '@/lib/server/types'
import { withLayout } from './layoutList'

const layout = (id: number): Layout<string> => ({
  id,
  table: 'positions',
  name: `Layout ${id}`,
  owner: 'first.user',
  is_own: true,
  is_shared: false,
  is_for_everyone: false,
  body: 'look',
  updated_at: '',
  updated_by: '',
})

describe('a layout just made', () => {
  it('joins the kept list at once, so a change waiting for it finds it before the list is read again', () => {
    const list: Layouts<string> = { layouts: [layout(1)], first: null }
    expect(withLayout(list, layout(2))?.layouts.map((l) => l.id)).toEqual([1, 2])
  })

  it('is not listed twice, and no list is made up when none was read', () => {
    const list: Layouts<string> = { layouts: [layout(1), layout(2)], first: null }
    expect(withLayout(list, layout(2))).toBe(list)
    expect(withLayout(undefined, layout(2))).toBeUndefined()
  })
})
