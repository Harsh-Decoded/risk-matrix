import { describe, expect, it } from 'vitest'
import { draftOf, draftSignature, dropOnto, hiddenOf, matchesSearch, moveNextTo, sameDraft, setFixed, setJoin, showAll, shownOf } from './columnDraft'

const cols = [
  { id: 'client', caption: 'Client', formula: false, visible: true, fixed: true, join: false },
  { id: 'scrip', caption: 'Scrip', formula: false, visible: true, fixed: false, join: false },
  { id: 'name', caption: 'Name', formula: false, visible: true, fixed: false, join: true },
  { id: 'family', caption: 'Family', formula: false, visible: false, fixed: false, join: false },
  { id: 'net_qty', caption: 'Net qty', formula: false, visible: true, fixed: false, join: false },
]

describe('column draft', () => {
  it('lists the shown columns fixed first and the hidden ones apart', () => {
    const d = setFixed(draftOf(cols), 'net_qty', true)
    expect(shownOf(d).map((c) => c.id)).toEqual(['client', 'net_qty', 'scrip', 'name'])
    expect(hiddenOf(d).map((c) => c.id)).toEqual(['family'])
  })

  it('searches every word of the query in the caption, any case', () => {
    expect(matchesSearch('Net qty CF', 'qty net')).toBe(true)
    expect(matchesSearch('Net qty CF', 'NET lots')).toBe(false)
    expect(matchesSearch('Client', '  ')).toBe(true)
  })

  it('moves a column next to another and leaves the rest in order', () => {
    const d = draftOf(cols)
    expect(moveNextTo(d, 'net_qty', 'scrip', false).map((c) => c.id)).toEqual(['client', 'net_qty', 'scrip', 'name', 'family'])
    expect(moveNextTo(d, 'client', 'name', true).map((c) => c.id)).toEqual(['scrip', 'name', 'client', 'family', 'net_qty'])
    expect(moveNextTo(d, 'client', 'gone', true)).toBe(d)
  })

  it('is the same draft until a column changes', () => {
    const d = draftOf(cols)
    expect(sameDraft(d, draftOf(cols))).toBe(true)
    expect(sameDraft(setJoin(d, 'name', false), d)).toBe(false)
  })

  it('shows every hidden column', () => {
    expect(hiddenOf(showAll(draftOf(cols)))).toEqual([])
  })

  it('drops a column before another of its own kind, showing or hiding it to match the list', () => {
    const d = draftOf(cols)
    expect(dropOnto(d, 'name', 'scrip', true).map((c) => c.id)).toEqual(['client', 'name', 'scrip', 'family', 'net_qty'])
    expect(dropOnto(d, 'name', 'client', true)).toBe(d)
    const shownFamily = dropOnto(d, 'family', 'net_qty', true)
    expect(shownFamily.find((c) => c.id === 'family')?.visible).toBe(true)
    expect(shownFamily.map((c) => c.id)).toEqual(['client', 'scrip', 'name', 'family', 'net_qty'])
    expect(dropOnto(d, 'scrip', null, false).find((c) => c.id === 'scrip')?.visible).toBe(false)
  })

  it('changes its signature with any column or state change, not with a copy', () => {
    const d = draftOf(cols)
    expect(draftSignature(draftOf(cols))).toBe(draftSignature(d))
    expect(draftSignature(setFixed(d, 'name', true))).not.toBe(draftSignature(d))
    expect(draftSignature(d.slice(1))).not.toBe(draftSignature(d))
  })
})
