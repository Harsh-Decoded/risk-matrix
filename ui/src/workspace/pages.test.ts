import { describe, expect, it } from 'vitest'
import { signedInUser } from '@/lib/server/samples.gen'
import type { Right } from '@/lib/server/types'
import { NUMBERED, PAGES, pagesByGroup, pagesOf } from './pages'

const paths = (rights: Right[]) => pagesOf({ ...signedInUser, rights }).map((p) => p.path)

describe('pages', () => {
  it('show only for a role with one of their rights', () => {
    expect(paths(['positions.read.own'])).not.toEqual(expect.arrayContaining(['/users']))
    expect(paths(['positions.read.own'])).not.toContain('/audit')
    expect(paths(['health.read'])).toContain('/health')
    expect(pagesOf(signedInUser)).toHaveLength(PAGES.length)
    expect(pagesOf(null)).toEqual([])
  })
  it('each stand in one group', () => {
    expect(pagesByGroup(PAGES).flatMap((g) => g.pages)).toHaveLength(PAGES.length)
    expect(pagesByGroup([])).toEqual([])
  })
  it('have a key only when they exist, and there are nine keys', () => {
    expect(NUMBERED.filter((path) => !PAGES.some((p) => p.path === path))).toEqual([])
    expect(NUMBERED.length).toBeLessThanOrEqual(9)
  })
})
