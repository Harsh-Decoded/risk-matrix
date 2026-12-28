// The layout sets: their list (the user's own and the shared ones), the active one (the user's choice, else the one for
// everybody), and what the window Layout sets does with them. Switching to a set or saving it lets go of the tabs that were
// picked by hand, so every grid opens what the set says. Sharing a set shares the user's own layouts in it too.
import { useCallback, useMemo, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useLatest } from '@/hooks/use-latest'
import { askLayouts, changeLayout, layoutsKey, useLayoutMutations, useLayouts } from '@/grid/layoutApi'
import { usePrefs, writePref, type Prefs } from '@/lib/prefs'
import { SETS_GRID, emptySet, pickedLayouts, readSet, setGrids, withPicked, type LayoutSetBody } from './core/layoutSets'
import type { SheetBody } from './core/sheet'
import { TABS_PREFIX, isTabsPref, pickedByHand } from './core/tabsPref'

const NO_PREFS: Prefs = {}

/** The layout that the active set opens on a grid (undefined: no set is active, or it says nothing about this grid). */
export function useSetPick(gridId: string): number | null | undefined {
  const list = useLayouts<LayoutSetBody>(SETS_GRID)
  const active = list.data?.layouts.find((l) => l.id === list.data?.first)
  return useMemo(() => (active ? readSet(active.body).picks[gridId]?.id : undefined), [active, gridId])
}

export function useLayoutSets() {
  const qc = useQueryClient()
  const list = useLayouts<LayoutSetBody>(SETS_GRID)
  const { create, update, remove, choose } = useLayoutMutations<LayoutSetBody>(SETS_GRID)
  const prefs = usePrefs().data ?? NO_PREFS
  const layouts = useMemo(() => list.data?.layouts ?? [], [list.data])
  const active = layouts.find((l) => l.id === list.data?.first) ?? null
  const set = useMemo(() => (active ? readSet(active.body) : emptySet()), [active])
  const picked = useMemo(() => pickedLayouts(prefs), [prefs])
  const grids = useMemo(() => setGrids(set, picked), [set, picked])
  const [pending, setPending] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const now = useLatest({ prefs, set, picked, active, create, update, remove, choose })

  const attempt = useCallback(async (f: () => Promise<void>): Promise<boolean> => {
    setPending(true)
    setError(null)
    try {
      await f()
      return true
    } catch (e) {
      setError(e)
      return false
    } finally {
      setPending(false)
    }
  }, [])

  /** Lets go of the tabs picked by hand (every grid, or one): those grids open the set's pick again. */
  const release = useCallback(
    async (only?: string) => {
      for (const [key, v] of Object.entries(now.current.prefs)) {
        if (!key.startsWith(TABS_PREFIX) || !isTabsPref(v) || !pickedByHand(v)) continue
        if (only !== undefined && key !== `${TABS_PREFIX}${only}`) continue
        await writePref(qc, key, { ...v, picked: false })
      }
    },
    [qc, now],
  )

  /** Shares the user's own layouts a set picks, so every user can open them. */
  const sharePicks = useCallback(
    async (body: LayoutSetBody) => {
      for (const [grid, p] of Object.entries(body.picks)) {
        if (p.id === null) continue
        const own = await askLayouts<SheetBody>(grid)
        const l = own.layouts.find((x) => x.id === p.id)
        if (!l || !l.is_own || l.is_shared) continue
        await changeLayout({ ...l, is_shared: true })
        await qc.invalidateQueries({ queryKey: layoutsKey(grid) })
      }
    },
    [qc],
  )

  /** Another set becomes active (null: the default set shared for everyone, if any); every grid opens its picks. */
  const switchTo = useCallback(
    (id: number | null) =>
      attempt(async () => {
        await now.current.choose.mutateAsync(id)
        await release()
      }),
    [attempt, now, release],
  )
  /** The active set takes every grid's hand-picked layout. */
  const save = useCallback(
    () =>
      attempt(async () => {
        const { active, set, picked, update } = now.current
        if (!active) return
        const body = withPicked(set, picked)
        await update.mutateAsync({ id: active.id, table: SETS_GRID, name: active.name, is_shared: active.is_shared, is_for_everyone: active.is_for_everyone, body })
        if (active.is_shared) await sharePicks(body)
        await release()
      }),
    [attempt, now, release, sharePicks],
  )
  /** A new set of the user's from what every grid opens now; it becomes the active set. */
  const saveAs = useCallback(
    (name: string, shared: boolean, globalDefault: boolean) =>
      attempt(async () => {
        const { set, picked, create, choose } = now.current
        const body = withPicked(set, picked)
        const made = await create.mutateAsync({ table: SETS_GRID, name, is_shared: shared || globalDefault, is_for_everyone: globalDefault, body })
        if (shared || globalDefault) await sharePicks(body)
        await choose.mutateAsync(made.id)
        await release()
      }),
    [attempt, now, release, sharePicks],
  )
  /** The active set (the user's own) shared with every user or not, the default for everyone (shared too) or not. */
  const setSharing = useCallback(
    (shared: boolean, globalDefault: boolean) =>
      attempt(async () => {
        const { active, update } = now.current
        if (!active) return
        const body = readSet(active.body)
        await update.mutateAsync({ id: active.id, table: SETS_GRID, name: active.name, is_shared: shared || globalDefault, is_for_everyone: globalDefault, body })
        if (shared || globalDefault) await sharePicks(body)
      }),
    [attempt, now, sharePicks],
  )
  /** Deletes the active set (the user's own): grids open their own default or first tab again. */
  const drop = useCallback(
    () =>
      attempt(async () => {
        const { active, remove } = now.current
        if (!active) return
        await remove.mutateAsync(active.id)
        await release()
      }),
    [attempt, now, release],
  )
  /** One grid back to the set's pick. */
  const undo = useCallback((grid: string) => void attempt(() => release(grid)), [attempt, release])
  /** Every grid back to the set's picks. */
  const undoAll = useCallback(() => void attempt(() => release()), [attempt, release])

  return {
    layouts,
    active,
    grids,
    changed: grids.filter((g) => g.changed).length,
    mine: active?.is_own === true,
    switchTo,
    save,
    saveAs,
    setSharing,
    remove: drop,
    undo,
    undoAll,
    pending,
    error: error ?? list.error,
  }
}
