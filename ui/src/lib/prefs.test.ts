import { describe, expect, it } from 'vitest'
import { sidebarModeOf, sidebarPrefsFor } from './prefs'

describe('sidebar mode', () => {
  it('reads the mode from shown and full', () => {
    expect(sidebarModeOf(false, false)).toBe('hidden')
    expect(sidebarModeOf(false, true)).toBe('hidden')
    expect(sidebarModeOf(true, false)).toBe('icons')
    expect(sidebarModeOf(true, true)).toBe('full')
  })
  it('writes a mode back as the two preferences', () => {
    expect(sidebarPrefsFor('icons', true)).toEqual({ shown: true, full: false })
    expect(sidebarPrefsFor('full', false)).toEqual({ shown: true, full: true })
  })
  it('keeps the rail or full choice while hidden', () => {
    expect(sidebarPrefsFor('hidden', true)).toEqual({ shown: false, full: true })
    expect(sidebarModeOf(true, sidebarPrefsFor('hidden', true).full)).toBe('full')
  })
})
