// The layouts of a grid, shown as its tabs. Each tab is a saved look. While auto save is on, a change is saved into its tab
// a moment after the last one, and at once when another tab opens or the page closes. While it is off, or when the
// server refuses, the change waits with a mark until Save or Discard. What waits outlives a change of page
// (`draftStores.ts`).
//
// Which tab opens (`core/tabsPref.ts`): the one the user picked, else the one of the active layout set, else the first one
// the server names, else the first tab. A user without a layout sees the built-in look as a tab; a change to it makes a
// layout of the user's own. A layout of somebody else is never changed: what one does to it stays on the screen until it
// is copied or discarded.
import { useCallback, useEffect, useMemo, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useLatest } from '@/hooks/use-latest'
import { layoutsKey, useLayoutMutations, useLayouts } from '@/grid/layoutApi'
import type { Layout, Layouts } from '@/lib/server/types'
import { isBool, usePref } from '@/lib/prefs'
import { useStore } from '@/lib/store'
import { useUser } from '@/lib/server/session'
import { toast } from '@/lib/toast'
import { nameTaken, nextLayoutName, sameName } from './core/layoutNames'
import { markedTab, withDraft, withDrafts, withRefused } from './core/drafts'
import type { SheetBody } from './core/sheet'
import { withLayout } from './core/layoutList'
import { BUILT_IN_KEY, builtInListed, isTabsPref, NO_TABS, TABS_PREFIX, openTab, tabKey, tabLook, tabNow, targetTab, type NamedTab, type TabsPref } from './core/tabsPref'
import { LayoutSaves } from './layoutSaves'
import { draftStore } from './draftStores'

export type SheetTab = { id: number | null; name: string; own: boolean; shared: boolean; globalDefault: boolean }
/** A tab: its layout's id, null for the built-in tab. */
type TabId = SheetTab['id']
/** What can change in a stored layout. */
type Fields = Partial<Pick<Layout<SheetBody>, 'name' | 'is_shared' | 'is_for_everyone' | 'body'>>

/** A layout the server did not take: said, never silent (the change stays on screen). */
const failed = (title: string) => (e: unknown) => toast.push({ tone: 'bad', title, body: e instanceof Error ? e.message : String(e) })

/** The user's auto save switch for every grid (on: a change saves into its layout a moment after it is made). */
export const useAutoSaveLayouts = () => usePref<boolean>('grid.autosave', true, isBool)

/**
 * `title` names the grid in the layout sets window; `setPick` is the layout the active layout set opens on this grid
 * (undefined: the set says nothing about it).
 */
export function useSheets(gridId: string, title: string, builtin: SheetBody, sanitize: (raw: unknown) => SheetBody, setPick: number | null | undefined) {
  const qc = useQueryClient()
  const me = useUser()?.id
  const list = useLayouts<SheetBody>(gridId)
  const muts = useLayoutMutations<SheetBody>(gridId)
  const [pref, setPref] = usePref<TabsPref>(`${TABS_PREFIX}${gridId}`, NO_TABS, isTabsPref)
  const [autoSave, setAutoSavePref] = useAutoSaveLayouts()
  const layouts = useMemo(() => list.data?.layouts ?? [], [list.data])
  const byId = useMemo(() => new Map(layouts.map((l) => [l.id, l])), [layouts])

  const tabs = useMemo((): SheetTab[] => {
    const rank = new Map(pref.order.map((id, i) => [id, i]))
    const sorted = [...layouts].sort((a, b) => (rank.get(a.id) ?? 1e9 + a.id) - (rank.get(b.id) ?? 1e9 + b.id))
    const own = sorted.filter((l) => l.is_own)
    const others = sorted.filter((l) => !l.is_own)
    const out: SheetTab[] = [...own, ...others].map((l) => ({ id: l.id, name: l.name, own: l.is_own, shared: l.is_shared, globalDefault: l.is_for_everyone }))
    return builtInListed(own.length, pref, setPick) ? [{ id: null, name: 'Built-in', own: true, shared: false, globalDefault: false }, ...out] : out
  }, [layouts, pref, setPick])

  const active = openTab(pref, tabs, setPick, list.data?.first ?? null)

  // changes not yet saved, by tab (also what shows while a save is on its way), kept for the browser tab outside the page
  const drafts$ = draftStore(gridId, me)
  // the layouts the built-in tab's first saves made, in order: a change named on the built-in tab before one goes there
  const [made, setMade] = useState<readonly number[]>([])
  const { drafts, refused } = useStore(drafts$)
  const saved = useMemo(() => {
    const l = active !== null ? byId.get(active) : undefined
    return l ? sanitize(l.body) : builtin
  }, [active, byId, sanitize, builtin])
  const body = drafts.get(tabKey(active)) ?? saved
  const activeLayout: Layout<SheetBody> | undefined = active !== null ? byId.get(active) : undefined
  const readOnly = !!activeLayout && !activeLayout.is_own

  const putDraft = useCallback((k: string, b: SheetBody | null) => drafts$.set(withDraft(drafts$.get(), k, b)), [drafts$])

  // The handlers read what they need when they run, so they stay the same functions while live data redraws the grid:
  // the preference setters and the save mutations are new objects on every draw, and handlers built on them would make
  // every header and line of the grid draw again on each tick.
  const { create, update, remove } = muts
  const now = useLatest({ body, active, readOnly, tabs, activeLayout, pref, setPref, setAutoSavePref, byId, create, update, remove, drafts, drafts$, made, layouts, sanitize, builtin, gridId, title, autoSave })

  /** The tab preference with `active` opened by the user (its name and the grid's title kept for the layout sets). */
  const pick = useCallback((p: TabsPref, id: number | null, name: string): TabsPref => ({ ...p, active: id, picked: true, name, title: now.current.title }), [now])

  const createView = useCallback(
    async (name: string, b: SheetBody) => {
      const { create, gridId } = now.current
      const made = await create.mutateAsync({ table: gridId, name, is_shared: false, is_for_everyone: false, body: b })
      // the list has it at once: a change waiting for it is saved into it even when the page has closed meanwhile (no list
      // is read again then) or reading the list again fails
      qc.setQueryData<Layouts<SheetBody>>(layoutsKey(gridId), (old) => withLayout(old, made))
      // the tabs as they are once the layout is made (the list may have changed while it was saved)
      const { setPref, pref, byId } = now.current
      setPref(pick({ ...pref, order: [...pref.order.filter((x) => byId.has(x)), made.id] }, made.id, made.name))
      return made
    },
    [qc, now, pick],
  )

  /**
   * Sends new fields of a stored layout with its other fields as they are stored (a new name does not take a change that
   * waits for Save with it). The list has them at once, so a change sent right after builds on them; when the server
   * refuses, the old ones come back and the reason is said.
   */
  const change = useCallback(
    async (l: Layout<SheetBody>, part: Fields, refused: string): Promise<boolean> => {
      const { update, gridId } = now.current
      const queryKey = layoutsKey(gridId)
      const patch = (p: Fields) =>
        qc.setQueryData<Layouts<SheetBody>>(queryKey, (old) => old && { ...old, layouts: old.layouts.map((x) => (x.id === l.id ? { ...x, ...p } : x)) })
      // a list asked for before this change must not bring the old fields back
      void qc.cancelQueries({ queryKey })
      patch(part)
      const next = { ...l, ...part }
      try {
        await update.mutateAsync({ id: l.id, table: gridId, name: next.name, is_shared: next.is_shared, is_for_everyone: next.is_for_everyone, body: next.body })
        return true
      } catch (e) {
        patch({ name: l.name, is_shared: l.is_shared, is_for_everyone: l.is_for_everyone, body: l.body })
        void qc.invalidateQueries({ queryKey })
        failed(refused)(e)
        return false
      }
    },
    [qc, now],
  )

  /** A layout as stored now: the list in the cache, with the changes sent since it was read (a layout just made too). */
  const layoutNow = useCallback((id: number) => qc.getQueryData<Layouts<SheetBody>>(layoutsKey(now.current.gridId))?.layouts.find((x) => x.id === id), [qc, now])

  const io = useLatest({ createView, change, layoutNow })
  const [saves] = useState(
    () =>
      new LayoutSaves({
        create: (name, b) => io.current.createView(name, b),
        update: (id, b) => {
          const l = io.current.layoutNow(id)
          return l ? io.current.change(l, { body: b }, 'Layout not saved') : Promise.resolve(false)
        },
        firstName: () => nextLayoutName(now.current.tabs.map((t) => t.name)),
        // the store of the user signed in now, not the one when the page opened
        setDrafts: (f) => {
          const s = now.current.drafts$
          s.set(withDrafts(s.get(), f))
        },
        failed: (what, e) => failed(what)(e),
        refused: (tab, on) => {
          const s = now.current.drafts$
          s.set(withRefused(s.get(), tabKey(tab), on))
        },
        made: (id) => setMade((m) => [...m, id]),
      }),
  )
  // a page change takes the grid away: what waits for its save is saved then, not dropped
  useEffect(() => saves.open(), [saves])

  /** The look a tab shows now, whichever tab is open (its waiting change, else its saved layout, else the built-in look). */
  const lookOf = useCallback(
    (id: TabId) => {
      const { drafts, byId, sanitize, builtin } = now.current
      return tabLook(id, drafts, byId, sanitize, builtin)
    },
    [now],
  )
  /** A tab as named now (an action that names it later finds it as it is listed then). */
  const namedNow = useCallback((id: TabId | NamedTab): NamedTab => (id !== null && typeof id === 'object' ? id : { id, firsts: now.current.made.length }), [now])
  /** The tab an action acts on: the one it names, else the open one (undefined: the tab it names is gone). */
  const targetOf = useCallback(
    (id?: TabId | NamedTab) => targetTab(id === undefined ? undefined : namedNow(id), now.current.active, now.current.tabs, now.current.made),
    [now, namedNow],
  )

  /**
   * A change to a tab, the open one unless another is named (the tab whose menu was used; the tab a column was hidden in,
   * for its Undo): shown at once; saved a moment after the last change while auto save is on. Gives the tab the change
   * went to, as named now (undefined: that tab is gone).
   */
  const setBody = useCallback(
    (f: (b: SheetBody) => SheetBody, tab?: TabId | NamedTab): NamedTab | undefined => {
      const { body: shown, active, autoSave, byId } = now.current
      const target = targetOf(tab)
      if (target === undefined) return undefined
      const body = target === active ? shown : lookOf(target)
      const next = f(body)
      if (next === body) return namedNow(target)
      putDraft(tabKey(target), next)
      // a layout someone else shared is never saved into
      const readOnly = target !== null && !byId.get(target)?.is_own
      if (!readOnly && autoSave) saves.later(next, target)
      return namedNow(target)
    },
    [now, putDraft, saves, lookOf, targetOf, namedNow],
  )

  /** Saves the open tab's waiting change now (auto save off, or before it runs). */
  const save = useCallback(() => {
    const { active, drafts, readOnly } = now.current
    const next = drafts.get(tabKey(active))
    if (!next || readOnly) return
    saves.cancel(active)
    saves.store(next, active)
  }, [now, saves])
  /** Drops the open tab's waiting change: the tab shows its saved look again. */
  const discard = useCallback(() => {
    const { active } = now.current
    saves.cancel(active)
    putDraft(tabKey(active), null)
  }, [now, putDraft, saves])
  /** Auto save on or off for every grid; turning it on saves the waiting change of every tab of the user's. */
  const setAutoSave = useCallback(
    (on: boolean) => {
      const { setAutoSavePref, drafts, byId, tabs } = now.current
      setAutoSavePref(on)
      if (!on) return
      for (const [k, next] of drafts) {
        const tab = k === BUILT_IN_KEY ? null : Number(k)
        const own = tab === null ? tabs.some((t) => t.id === null) : byId.get(tab)?.is_own === true
        if (!own) continue
        saves.cancel(tab)
        saves.store(next, tab)
      }
    },
    [now, saves],
  )

  /** Opens a tab; what waits for its save is saved now. */
  const select = useCallback(
    (id: TabId) => {
      saves.flush()
      const { setPref, pref, tabs } = now.current
      setPref(pick(pref, id, tabs.find((t) => t.id === id)?.name ?? 'Built-in'))
    },
    [now, pick, saves],
  )
  /** A copy of a tab (the open one unless another is named), with its waiting change, as a new layout of the user's. */
  const duplicate = useCallback(
    (id?: TabId) => {
      const target = targetOf(id)
      if (target === undefined) return
      void createView(nextLayoutName(now.current.tabs.map((t) => t.name)), lookOf(target)).catch(failed('New layout not made'))
    },
    [now, createView, lookOf, targetOf],
  )
  /** A layout's new name, and the tab preference's copy of it when that layout is the one picked. */
  const renameLayout = useCallback(
    (l: Layout<SheetBody>, n: string) =>
      void change(l, { name: n }, 'Layout not renamed').then((ok) => {
        const { pref, setPref } = now.current
        if (ok && pref.picked && pref.active === l.id) setPref({ ...pref, name: n })
      }),
    [change, now],
  )
  /**
   * A new name for a layout of the user's; the built-in tab (null) becomes a layout of the user's with that name and the
   * built-in tab's own look. False when the name is refused: another layout of the user's has it.
   */
  const rename = useCallback(
    (id: TabId, name: string): boolean => {
      const { byId, tabs } = now.current
      const n = name.trim().slice(0, 80)
      const l = id !== null ? byId.get(id) : undefined
      if (!n || (id !== null && (!l || !l.is_own || l.name === n))) return true
      if (nameTaken(tabs, id, n)) {
        toast.push({ tone: 'warn', title: 'Name already in use', body: 'Another layout of yours has this name. Pick another one.' })
        return false
      }
      if (l) {
        renameLayout(l, n)
        return true
      }
      const first = saves.pendingFirst
      if (first) {
        // the built-in tab's first save is on its way: the name goes to the layout it makes, never to a second one
        void first.then((made) => made && renameLayout(layoutNow(made.id) ?? made, n))
      } else {
        // the name takes the built-in tab's look (its waiting change, else the built-in look): no second layout from its
        // auto save
        saves.cancel(null)
        void saves.first(n, lookOf(null), 'Layout not renamed')
      }
      return true
    },
    [now, saves, renameLayout, layoutNow, lookOf],
  )
  /** A layout of the user's shared with every user or not, and made the default for everyone (shared too) or not. */
  const setSharing = useCallback(
    (id: number, shared: boolean, globalDefault: boolean) => {
      const { byId } = now.current
      const l = byId.get(id)
      if (!l || !l.is_own) return
      void change(l, { is_shared: shared || globalDefault, is_for_everyone: globalDefault }, 'Sharing not changed')
    },
    [now, change],
  )
  const drop = useCallback(
    (id: number) => {
      const { byId, remove, active, setPref, tabs, pref } = now.current
      const l = byId.get(id)
      if (!l || !l.is_own) return
      saves.cancel(id)
      remove.mutateAsync(id).catch(failed('Layout not deleted'))
      putDraft(tabKey(id), null)
      if (active === id) {
        const next = tabs.find((t) => t.id !== id)
        setPref(pick({ ...pref, order: pref.order.filter((x) => x !== id) }, next?.id ?? null, next?.name ?? 'Built-in'))
      }
    },
    [now, putDraft, pick, saves],
  )
  /** A tab (the open one unless another is named) back to the page's built-in look. */
  const reset = useCallback((id?: TabId) => void setBody(() => now.current.builtin, id), [setBody, now])
  /**
   * One layout (the open one unless another is named; none when that one is gone), or every layout of the user's, as name
   * and look (a file's layouts).
   */
  const views = useCallback(
    (all: boolean, id?: TabId): { name: string; body: SheetBody }[] => {
      const { tabs, layouts } = now.current
      if (!all) {
        const target = targetOf(id)
        if (target === undefined) return []
        return [{ name: tabs.find((t) => t.id === target)?.name ?? 'Layout', body: lookOf(target) }]
      }
      const own = layouts.filter((l) => l.is_own).map((l) => ({ name: l.name, body: lookOf(l.id) }))
      return own.length ? own : [{ name: 'Built-in', body: lookOf(null) }]
    },
    [now, lookOf, targetOf],
  )
  /** Layouts from a file, each a new layout of the user's (a name already used gets the next free one). */
  const addViews = useCallback(
    async (list: readonly { name: string; body: SheetBody }[]) => {
      const names = now.current.tabs.map((t) => t.name)
      try {
        for (const v of list) {
          const name = names.some((n) => sameName(n, v.name)) ? nextLayoutName(names) : v.name
          names.push(name)
          await createView(name, v.body)
        }
      } catch (e) {
        failed('Import stopped')(e)
      }
    },
    [now, createView],
  )
  /** Changes not saved (a layout shared by someone else, auto save off, a refused save, or a save still on its way). */
  const unsaved = drafts.has(tabKey(active))
  /**
   * Whether a tab, open or not, has a change that is not saved and will not be by itself: a layout shared by someone else
   * (never saved into), auto save off, or the server refused its last save.
   */
  const marked = useCallback(
    (id: TabId) => markedTab({ drafts, refused }, tabKey(id), id === null || byId.get(id)?.is_own === true, autoSave),
    [drafts, refused, autoSave, byId],
  )
  /** The open tab's change waits for Save or Discard (a layout shared by someone else is copied or discarded instead). */
  const waiting = !readOnly && marked(active)
  /** A tab as named now, and a tab named earlier as it is listed now (the name box of a tab follows it). */
  const namedTab = useCallback((id: TabId): NamedTab => ({ id, firsts: made.length }), [made])
  const tabNamed = useCallback((n: NamedTab) => tabNow(n, tabs, made), [tabs, made])
  /** The open layout as the layout sets record it. */
  const open = useMemo(() => ({ id: active, name: tabs.find((t) => t.id === active)?.name ?? 'Built-in' }), [active, tabs])

  const loading = list.isLoading
  // one object while nothing in it changes, so the tabs do not redraw on a live tick
  return useMemo(
    () => ({
      tabs,
      active,
      open,
      body,
      setBody,
      select,
      duplicate,
      rename,
      setSharing,
      remove: drop,
      reset,
      views,
      addViews,
      readOnly,
      unsaved,
      marked,
      waiting,
      namedTab,
      tabNamed,
      autoSave,
      setAutoSave,
      save,
      discard,
      loading,
    }),
    [tabs, active, open, body, setBody, select, duplicate, rename, setSharing, drop, reset, views, addViews, readOnly, unsaved, marked, waiting, namedTab, tabNamed, autoSave, setAutoSave, save, discard, loading],
  )
}

export type Sheets = ReturnType<typeof useSheets>
