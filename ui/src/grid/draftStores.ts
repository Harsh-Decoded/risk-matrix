// Each grid's layout changes not saved yet, kept for the browser tab outside the page: going to another page and back
// keeps them, with their marks (a reload does not). Each signed-in user has their own: signing out does not reload the
// page, and the next user on the same browser tab must never see, or save, the last one's changes.
import { createStore, type Store } from '@/lib/store'
import { NO_DRAFTS, type DraftState } from './core/drafts'

const stores = new Map<string, Store<DraftState>>()

/** The store of the grid saved as `grid` for the signed-in user `user` (one per grid and user for the browser tab). */
export function draftStore(grid: string, user: number | string | undefined): Store<DraftState> {
  const key = `${grid}\u0001${user ?? ''}`
  let s = stores.get(key)
  if (!s) {
    s = createStore(NO_DRAFTS)
    stores.set(key, s)
  }
  return s
}
