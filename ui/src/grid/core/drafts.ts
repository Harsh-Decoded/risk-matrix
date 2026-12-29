// A grid's layout changes not saved yet, by tab key, and the tabs whose last save the server refused (their change is
// marked, with Save, even while auto save is on).
import type { SheetBody } from './sheet'

export type Drafts = ReadonlyMap<string, SheetBody>
export type DraftState = { drafts: Drafts; refused: ReadonlySet<string> }
export const NO_DRAFTS: DraftState = { drafts: new Map(), refused: new Set() }

/** A tab's change; null: none (the tab shows its saved look), and no refusal is left for it either. */
export function withDraft(s: DraftState, k: string, b: SheetBody | null): DraftState {
  if (b) return s.drafts.get(k) === b ? s : { ...s, drafts: new Map(s.drafts).set(k, b) }
  if (!s.drafts.has(k) && !s.refused.has(k)) return s
  const drafts = new Map(s.drafts)
  drafts.delete(k)
  const refused = new Set(s.refused)
  refused.delete(k)
  return { drafts, refused }
}

/** The changes as `f` leaves them (a saved change leaves its tab, a change moves to the layout just made). */
export function withDrafts(s: DraftState, f: (d: Drafts) => Drafts): DraftState {
  const drafts = f(s.drafts)
  return drafts === s.drafts ? s : { ...s, drafts }
}

/** Whether the server refused the last save of a tab (a later save that goes through takes the mark away). */
export function withRefused(s: DraftState, k: string, on: boolean): DraftState {
  if (s.refused.has(k) === on) return s
  const refused = new Set(s.refused)
  if (on) refused.add(k)
  else refused.delete(k)
  return { ...s, refused }
}

/**
 * Whether a tab's change is marked as not saved: it is on a layout someone else shared (never saved into), auto save is
 * off, or the server refused its last save. A change on its way to the server is not marked.
 */
export function markedTab(s: DraftState, key: string, own: boolean, autoSave: boolean): boolean {
  return s.drafts.has(key) && (!own || !autoSave || s.refused.has(key))
}
