import { describe, expect, it } from 'vitest'
import { markedTab, withDrafts, NO_DRAFTS, withDraft, withRefused } from './drafts'
import { defaultSheet } from './sheet'

const a = { ...defaultSheet(), money: 'lakhs' as const }

describe('changes not saved yet', () => {
  it('keep a tab’s change until it is dropped, and a dropped change leaves no refusal behind', () => {
    const s = withRefused(withDraft(NO_DRAFTS, '7', a), '7', true)
    expect(s.drafts.get('7')).toBe(a)
    expect(s.refused.has('7')).toBe(true)
    const dropped = withDraft(s, '7', null)
    expect(dropped.drafts.size).toBe(0)
    expect(dropped.refused.size).toBe(0)
  })

  it('stay the same object when nothing changes, so nothing draws again', () => {
    const s = withDraft(NO_DRAFTS, '7', a)
    expect(withDraft(s, '7', a)).toBe(s)
    expect(withDraft(s, '8', null)).toBe(s)
    expect(withRefused(s, '7', false)).toBe(s)
    expect(withDrafts(s, (d) => d)).toBe(s)
  })

  it('take a refusal away when a later save goes through', () => {
    const s = withRefused(withDraft(NO_DRAFTS, '7', a), '7', true)
    expect(withRefused(s, '7', false).refused.has('7')).toBe(false)
    expect(withRefused(s, '7', false).drafts.get('7')).toBe(a)
  })
})

describe('a change marked as not saved', () => {
  const s = withDraft(NO_DRAFTS, '7', a)
  it('is one on a layout someone else shared, or any while auto save is off', () => {
    expect(markedTab(s, '7', false, true)).toBe(true)
    expect(markedTab(s, '7', true, false)).toBe(true)
  })

  it('is one whose last save the server refused, auto save on or not', () => {
    expect(markedTab(withRefused(s, '7', true), '7', true, true)).toBe(true)
  })

  it('is never one on its way to the server, nor a tab with no change', () => {
    expect(markedTab(s, '7', true, true)).toBe(false)
    expect(markedTab(s, '8', false, false)).toBe(false)
  })
})
