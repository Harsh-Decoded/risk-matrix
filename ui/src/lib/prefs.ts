// What a user sets for the screens: row size, sidebar, status bar, layouts of tables. It follows the user to every
// browser. A change shows at once, and the server catches up.
import { useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { api } from './server/api'
import type { Preferences } from './server/types'

export type Prefs = Record<string, unknown>

const KEY = ['preferences'] as const

export function usePrefs() {
  return useQuery({ queryKey: KEY, queryFn: () => api<Preferences>('/api/preferences').then((r) => r.preferences as Prefs), staleTime: Infinity })
}

/** The preferences at this moment. What a page has drawn can be older. */
export const prefsNow = (qc: QueryClient) => qc.getQueryData<Prefs>(KEY)

/** The last write of each preference, which the next one waits for: the server keeps what comes last. */
const writes = new Map<string, Promise<boolean>>()

/**
 * Writes one preference (null removes it): the cache changes at once, the server catches up; on failure the cache is
 * read again from the server. Says whether it is saved. For code outside a component's own preference (the grid's
 * auto-saved drafts).
 */
export async function writePref(qc: QueryClient, key: string, value: unknown): Promise<boolean> {
  qc.setQueryData<Prefs>(KEY, (old) => {
    const next = { ...old }
    if (value === null) delete next[key]
    else next[key] = value
    return next
  })
  const path = `/api/preferences/${encodeURIComponent(key)}`
  const send = () => (value === null ? api(path, { method: 'DELETE' }) : api(path, { method: 'PUT', json: { value } }))
  const isSaved = (writes.get(key) ?? Promise.resolve(true)).then(send).then(
    () => true,
    () => false,
  )
  writes.set(key, isSaved)
  if (await isSaved) return true
  // a later write says itself what stands on the server
  if (writes.get(key) === isSaved) await qc.invalidateQueries({ queryKey: KEY })
  return false
}

/** One preference with a typed default, and its setter (null = back to the default). */
export function usePref<T>(key: string, fallback: T, valid: (v: unknown) => v is T): [T, (v: T | null) => void] {
  const qc = useQueryClient()
  const q = usePrefs()
  const raw = q.data?.[key]
  return [valid(raw) ? raw : fallback, (v) => void writePref(qc, key, v)]
}

export const isBool = (v: unknown): v is boolean => typeof v === 'boolean'
const isStrings = (v: unknown): v is string[] => Array.isArray(v) && v.every((x) => typeof x === 'string')

/** How high the rows of tables are, in pixels. */
export type Density = 'compact' | 'normal' | 'relaxed'
export const DENSITY_ROW: Record<Density, number> = { compact: 22, normal: 28, relaxed: 34 }
export const isDensity = (v: unknown): v is Density => v === 'compact' || v === 'normal' || v === 'relaxed'

/** The row size, one choice for every table; `fallback` until the user picks one. */
export function useDensity(fallback: Density): [Density, (d: Density | null) => void] {
  return usePref<Density>('grid.density', fallback, isDensity)
}

/** Whether a message appears when an alert is raised. */
export const useAlertMessages = () => usePref<boolean>('shell.alert-messages', true, isBool)

/** Kinds of row marks turned off, one choice for every table. */
export function useMarksOff(): [string[], (off: string[] | null) => void] {
  return usePref<string[]>('grid.marks_off', [], isStrings)
}

/** The page list on a computer: a rail of group icons, the full list, or hidden (offcanvas). */
export type SidebarMode = 'icons' | 'full' | 'hidden'

export const sidebarModeOf = (shown: boolean, full: boolean): SidebarMode => (!shown ? 'hidden' : full ? 'full' : 'icons')

/** The two preferences for a mode; Hidden keeps the rail / full choice, so showing it again brings that back. */
export const sidebarPrefsFor = (mode: SidebarMode, full: boolean): { shown: boolean; full: boolean } =>
  mode === 'hidden' ? { shown: false, full } : { shown: true, full: mode === 'full' }

/**
 * The sidebar's mode, kept as two preferences so each control changes one thing: shown or hidden (Ctrl B and the
 * button at the top left) and the rail or the full list (the button at the sidebar's foot).
 */
export function useSidebarMode() {
  const [shown, setShown] = usePref<boolean>('shell.sidebar.open', true, isBool)
  const [full, setFull] = usePref<boolean>('shell.sidebar.full', false, isBool)
  const mode = sidebarModeOf(shown, full)
  const setMode = (m: SidebarMode) => {
    const next = sidebarPrefsFor(m, full)
    if (next.shown !== shown) setShown(next.shown)
    if (next.full !== full) setFull(next.full)
  }
  return { mode, shown, full, setMode, toggleShown: () => setShown(!shown), toggleFull: () => setFull(!full) }
}

/** Groups of the full page list folded by the user (group ids). */
export function useFoldedGroups(): [string[], (ids: string[] | null) => void] {
  return usePref<string[]>('shell.sidebar.folded', [], isStrings)
}

/** Where the rail's group buttons sit: the middle of the rail or its top. */
export type RailAlign = 'center' | 'top'
const isRailAlign = (v: unknown): v is RailAlign => v === 'center' || v === 'top'

export function useRailAlign(): [RailAlign, (v: RailAlign | null) => void] {
  return usePref<RailAlign>('shell.sidebar.align', 'center', isRailAlign)
}
