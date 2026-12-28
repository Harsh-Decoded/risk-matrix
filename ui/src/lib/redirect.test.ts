import { expect, it } from 'vitest'
import { safeRedirect } from './redirect'

it('signing in never leads to another site', () => {
  expect(safeRedirect('/users?x=1')).toBe('/users?x=1')
  expect(safeRedirect(undefined)).toBe('/')
  expect(safeRedirect('//evil.example')).toBe('/')
  expect(safeRedirect('/\\evil.example')).toBe('/')
  expect(safeRedirect('https://evil.example')).toBe('/')
  expect(safeRedirect('/login?redirect=/')).toBe('/')
})
