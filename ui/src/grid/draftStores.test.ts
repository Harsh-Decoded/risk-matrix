import { describe, expect, it } from 'vitest'
import { withDraft } from './core/drafts'
import { defaultSheet } from './core/sheet'
import { draftStore } from './draftStores'

describe('the changes not saved yet of a grid', () => {
  it('are kept per user: the next user signed in on the same browser tab starts with none', () => {
    const first = draftStore('clients', 1)
    first.set(withDraft(first.get(), '7', defaultSheet()))
    expect(draftStore('clients', 1)).toBe(first)
    expect(draftStore('clients', 1).get().drafts.has('7')).toBe(true)
    expect(draftStore('clients', 2).get().drafts.size).toBe(0)
    expect(draftStore('grid.other', 1).get().drafts.size).toBe(0)
  })
})
