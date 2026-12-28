import { describe, expect, it } from 'vitest'
import { defaultSheet, type SheetBody } from './sheet'
import { BUILT_IN_KEY, builtInListed, isTabsPref, openTab, pickedByHand, tabKey, tabLook, tabNow, targetTab, type TabsPref } from './tabsPref'

const builtInTab = { id: null }
// a user with no layout of their own: the built-in tab, then a layout shared as the default for everyone
const noneOwn = [builtInTab, { id: 9 }]
// a user with layouts of their own: no built-in tab
const ownTabs = [{ id: 7 }, { id: 8 }, { id: 9 }]
const pref = (p: Partial<TabsPref>): TabsPref => ({ active: null, order: [], ...p })

describe('which tab opens', () => {
  it('opens the tab picked by hand, else the set’s pick, else the server’s default, else the first tab', () => {
    expect(openTab(pref({ active: 8, picked: true }), ownTabs, 7, 9)).toBe(8)
    expect(openTab(pref({ active: 8, picked: false }), ownTabs, 7, 9)).toBe(7)
    expect(openTab(pref({}), ownTabs, undefined, 9)).toBe(9)
    expect(openTab(pref({}), ownTabs, undefined, null)).toBe(7)
    // a pick of a layout that is gone falls through
    expect(openTab(pref({ active: 3, picked: true }), ownTabs, 4, 5)).toBe(7)
  })

  it('opens the built-in tab picked by hand while it is listed, over a layout shared as the default', () => {
    expect(openTab(pref({ active: null, picked: true }), noneOwn, undefined, 9)).toBeNull()
    expect(openTab(pref({ active: null, picked: true }), noneOwn, 9, 9)).toBeNull()
  })

  it('opens the built-in tab a layout set picks while it is listed', () => {
    expect(openTab(pref({}), noneOwn, null, 9)).toBeNull()
    expect(openTab(pref({ active: 9, picked: true }), noneOwn, null, null)).toBe(9)
  })

  it('lists the built-in tab beside layouts of the user’s own once it is picked, by hand or by a set, and opens it', () => {
    expect(builtInListed(0, pref({}), undefined)).toBe(true)
    expect(builtInListed(2, pref({}), undefined)).toBe(false)
    expect(builtInListed(2, pref({ active: null, picked: true }), undefined)).toBe(true)
    expect(builtInListed(2, pref({}), null)).toBe(true)
    // an older preference naming no tab picked nothing
    expect(builtInListed(2, pref({ active: null }), undefined)).toBe(false)
    const withBuiltIn = [builtInTab, ...ownTabs]
    expect(openTab(pref({ active: null, picked: true }), withBuiltIn, undefined, 9)).toBeNull()
    expect(openTab(pref({}), withBuiltIn, null, 9)).toBeNull()
    // a tab picked by hand still wins over the set's pick of the built-in look
    expect(openTab(pref({ active: 8, picked: true }), withBuiltIn, null, 9)).toBe(8)
  })

  it('reads an older preference without `picked`: a tab it names was picked, no tab was not', () => {
    expect(pickedByHand(pref({ active: 8 }))).toBe(true)
    expect(pickedByHand(pref({ active: null }))).toBe(false)
    expect(openTab(pref({ active: null }), noneOwn, undefined, 9)).toBe(9)
    expect(isTabsPref({ active: null, order: [] })).toBe(true)
    expect(isTabsPref({ active: 'x', order: [] })).toBe(false)
  })
})

describe('the look of a tab', () => {
  const sanitize = (raw: unknown) => raw as SheetBody
  const builtin = { ...defaultSheet(), levels: ['client_code'] }
  const morning: SheetBody = { ...defaultSheet(), sub: 'boxes' }
  const eod: SheetBody = { ...defaultSheet(), levels: ['client_code', 'symbol'] }
  const eodChanged: SheetBody = { ...eod, money: 'lakhs' }
  const layouts = new Map([
    [7, { body: morning }],
    [8, { body: eod }],
  ])

  it('is the tab’s own, whichever tab is open: its waiting change, else its saved layout', () => {
    // tab 7 is open with a change of its own; the menu of tab 8 asks for tab 8's look
    const drafts = new Map([[tabKey(7), { ...morning, money: 'crores' } as SheetBody]])
    expect(tabLook(8, drafts, layouts, sanitize, builtin)).toBe(eod)
    expect(tabLook(8, new Map([[tabKey(8), eodChanged]]), layouts, sanitize, builtin)).toBe(eodChanged)
  })

  it('is the built-in look for the built-in tab (its own waiting change first), not the open layout’s', () => {
    expect(tabLook(null, new Map([[tabKey(7), morning]]), layouts, sanitize, builtin)).toBe(builtin)
    const named: SheetBody = { ...builtin, sub: 'boxes' }
    expect(tabLook(null, new Map([[BUILT_IN_KEY, named]]), layouts, sanitize, builtin)).toBe(named)
    expect(tabKey(null)).toBe('built-in')
    expect(tabKey(12)).toBe('12')
  })
})

describe('a tab named earlier, as it is listed now', () => {
  const now = (id: number | null, firsts = 0) => ({ id, firsts })
  it('is the same tab while it is listed, and nothing once it is gone', () => {
    expect(tabNow(now(8), ownTabs, [])).toBe(8)
    expect(tabNow(now(4), ownTabs, [])).toBeUndefined()
    expect(tabNow(now(null), noneOwn, [])).toBeNull()
  })

  it('is the layout the built-in tab became, once its first save made it', () => {
    expect(tabNow(now(null), [{ id: 7 }], [7])).toBe(7)
    expect(tabNow(now(null), [{ id: 7 }], [])).toBeUndefined()
    expect(tabNow(now(null), [{ id: 8 }], [7])).toBeUndefined()
  })

  it('is that layout though the active layout set keeps the built-in tab listed', () => {
    const tabs = [{ id: null }, { id: 3 }, { id: 5 }]
    expect(tabNow(now(null), tabs, [5])).toBe(5)
    // a later first save (a new change on the built-in tab) is not the one this change went to
    expect(tabNow(now(null), tabs, [5, 6])).toBe(5)
  })

  it('is the built-in tab itself when it was named after its first save', () => {
    expect(tabNow(now(null, 1), [{ id: null }, { id: 3 }, { id: 5 }], [5])).toBeNull()
  })
})

describe('the tab an action acts on', () => {
  const now = (id: number | null, firsts = 0) => ({ id, firsts })
  it('is the open tab when the action names none', () => {
    expect(targetTab(undefined, 8, ownTabs, [])).toBe(8)
    expect(targetTab(undefined, null, noneOwn, [])).toBeNull()
  })

  it('is the tab whose menu was used, not the open one', () => {
    expect(targetTab(now(9), 7, ownTabs, [])).toBe(9)
  })

  it('is the built-in tab when its own menu is used while a shared layout is open', () => {
    // the built-in tab (null) must not read as "no tab named" and fall back to the open layout
    expect(targetTab(now(null), 9, noneOwn, [])).toBeNull()
  })

  it('is nothing when the tab it names is gone, and the new layout once the built-in tab became one', () => {
    expect(targetTab(now(4), 7, ownTabs, [])).toBeUndefined()
    expect(targetTab(now(null), 7, [{ id: 7 }], [7])).toBe(7)
  })
})
