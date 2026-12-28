// Layout sets: one name for the layout every grid opens ("Morning": Client portfolio opens its Morning layout, All
// positions its Risk layout). A set records a pick per grid; switching to a set makes every grid open its pick, and a
// tab the user then picks by hand on a grid wins there until the set is switched or saved again. Sets are saved
// layouts of the table `layout-sets` on the server: the user's own, shared with every user, or the default for users
// who have not picked a set.
import { TABS_PREFIX, isTabsPref, pickedByHand, type TabsPref } from './tabsPref'

export const SETS_GRID = 'layout-sets'

/** A grid's layout in a set: its id (null = the built-in look), and names for the window. */
export type SetPick = { id: number | null; name: string; title: string }
export type LayoutSetBody = { v: 1; picks: Record<string, SetPick> }

export const emptySet = (): LayoutSetBody => ({ v: 1, picks: {} })

const isRecord = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)

/** A stored set brought into shape (anything malformed left out). */
export function readSet(raw: unknown): LayoutSetBody {
  const out = emptySet()
  if (!isRecord(raw) || !isRecord(raw.picks)) return out
  for (const [grid, p] of Object.entries(raw.picks)) {
    if (!isRecord(p) || (p.id !== null && typeof p.id !== 'number') || typeof p.name !== 'string') continue
    out.picks[grid] = { id: p.id, name: p.name.slice(0, 80), title: typeof p.title === 'string' ? p.title.slice(0, 120) : grid }
  }
  return out
}

/** The layout each grid has open by the user's own pick, from the preferences (grids where the set decides are left out). */
export function pickedLayouts(prefs: Readonly<Record<string, unknown>>): Map<string, SetPick> {
  const out = new Map<string, SetPick>()
  for (const [key, v] of Object.entries(prefs)) {
    if (!key.startsWith(TABS_PREFIX) || !isTabsPref(v)) continue
    const p: TabsPref = v
    if (!pickedByHand(p)) continue
    const grid = key.slice(TABS_PREFIX.length)
    out.set(grid, { id: p.active, name: p.name ?? (p.active === null ? 'Built-in' : 'a layout'), title: p.title ?? grid })
  }
  return out
}

/**
 * The name a pick's layout has now, from the grid's list (it may have been renamed since the set was saved); null when
 * the list no longer has it. Until the list is read, the name the set was saved with.
 */
export const nameNow = (p: SetPick, layouts: readonly { id: number; name: string }[] | undefined): string | null =>
  p.id === null || !layouts ? p.name : (layouts.find((l) => l.id === p.id)?.name ?? null)

/** A grid as the layout sets window lists it: the set's pick, the layout picked by hand, and whether they differ. */
export type SetGrid = { grid: string; title: string; pick: SetPick | undefined; picked: SetPick | undefined; changed: boolean }

export function setGrids(set: LayoutSetBody, picked: ReadonlyMap<string, SetPick>): SetGrid[] {
  const grids = new Set([...Object.keys(set.picks), ...picked.keys()])
  return [...grids]
    .map((grid) => {
      const pick = set.picks[grid]
      const own = picked.get(grid)
      return { grid, title: own?.title ?? pick?.title ?? grid, pick, picked: own, changed: !!own && own.id !== (pick?.id ?? null) }
    })
    .sort((a, b) => a.title.localeCompare(b.title))
}

/** The set with each grid's hand-picked layout recorded (the grids where the set decides keep their pick). */
export function withPicked(set: LayoutSetBody, picked: ReadonlyMap<string, SetPick>): LayoutSetBody {
  const picks = { ...set.picks }
  for (const [grid, p] of picked) picks[grid] = p
  return { v: 1, picks }
}
