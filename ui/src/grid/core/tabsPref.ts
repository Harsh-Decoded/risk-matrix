// A grid's tabs. The user's preference `tabs.<gridId>`: the tabs' order, the tab the user opened on this grid
// (`picked`: a tab the user chose wins over the layout set's pick), and that tab's name and the grid's title, so the
// layout sets window can list grids that are not on screen. Also which tab opens, and the look a tab shows.
import type { SheetBody } from './sheet'

export type TabsPref = { active: number | null; order: number[]; picked?: boolean; name?: string; title?: string }

export const NO_TABS: TabsPref = { active: null, order: [] }
export const TABS_PREFIX = 'tabs.'

export const isTabsPref = (v: unknown): v is TabsPref => {
  const p = v as TabsPref
  return (
    !!p &&
    typeof p === 'object' &&
    Array.isArray(p.order) &&
    (p.active === null || typeof p.active === 'number') &&
    (p.picked === undefined || typeof p.picked === 'boolean') &&
    (p.name === undefined || typeof p.name === 'string') &&
    (p.title === undefined || typeof p.title === 'string')
  )
}

/** Whether the user picked the tab the preference names (an older preference has no `picked`: a tab it names was picked). */
export const pickedByHand = (p: TabsPref): boolean => p.picked ?? p.active !== null

/** A tab as these rules see it: its layout's id, null for the built-in tab. */
type TabRef = { readonly id: number | null }

const listed = (tabs: readonly TabRef[], id: number | null) => tabs.some((t) => t.id === id)

/**
 * Whether the built-in tab is listed: while the user has no layout of their own, and whenever the built-in look is picked
 * for this grid, by hand or by the active layout set (`setPick` null), beside the user's own layouts.
 */
export const builtInListed = (ownLayouts: number, pref: TabsPref, setPick: number | null | undefined): boolean =>
  ownLayouts === 0 || (pickedByHand(pref) && pref.active === null) || setPick === null

/**
 * Which tab opens: the one the user picked on this grid, else the one the active layout set picks for it (`setPick`;
 * undefined: the set says nothing about this grid), else the layout the server names as the user's default (their own,
 * or the one shared as the default for everyone; null: none), else the first tab. A pick of the built-in tab (null)
 * opens it: it is then listed (`builtInListed`).
 */
export function openTab(pref: TabsPref, tabs: readonly TabRef[], setPick: number | null | undefined, serverDefault: number | null): number | null {
  if (pickedByHand(pref) && listed(tabs, pref.active)) return pref.active
  if (setPick !== undefined && listed(tabs, setPick)) return setPick
  if (serverDefault !== null && listed(tabs, serverDefault)) return serverDefault
  return tabs[0]?.id ?? null
}

/** The key a tab's waiting change is kept under. */
export const BUILT_IN_KEY = 'built-in'
export const tabKey = (id: number | null) => (id === null ? BUILT_IN_KEY : String(id))

/**
 * The look a tab shows, whichever tab is open: its waiting change, else its saved layout (brought into shape), else (the
 * built-in tab, or a layout that is gone) the page's built-in look.
 */
export function tabLook(
  id: number | null,
  drafts: ReadonlyMap<string, SheetBody>,
  layouts: ReadonlyMap<number, { body: unknown }>,
  sanitize: (raw: unknown) => SheetBody,
  builtin: SheetBody,
): SheetBody {
  const draft = drafts.get(tabKey(id))
  if (draft) return draft
  const l = id === null ? undefined : layouts.get(id)
  return l ? sanitize(l.body) : builtin
}

/** A tab as an action named it; `firsts`: how many layouts the built-in tab's first saves had made by then. */
export type NamedTab = { readonly id: number | null; readonly firsts: number }

/**
 * A tab named earlier (the one a column was hidden in), as it is listed now: the built-in tab whose first save ran after it
 * was named is the layout that save made, as its change went there (even while the active layout set keeps the built-in
 * tab listed); undefined when the tab is gone. `made`: the layouts the built-in tab's first saves made, in order.
 */
export function tabNow(named: NamedTab, tabs: readonly TabRef[], made: readonly number[]): number | null | undefined {
  const id = named.id === null ? (made[named.firsts] ?? null) : named.id
  return listed(tabs, id) ? id : undefined
}

/**
 * The tab an action acts on: the one it names, as listed now (a tab's own menu names its tab, which need not be the open
 * one; the built-in tab named is the built-in tab, never the open layout), else the open one. Undefined when the tab it
 * names is gone: the action then does nothing.
 */
export function targetTab(named: NamedTab | undefined, open: number | null, tabs: readonly TabRef[], made: readonly number[]): number | null | undefined {
  return named === undefined ? open : tabNow(named, tabs, made)
}
