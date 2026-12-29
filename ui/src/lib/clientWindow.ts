// The window of one client. Any table, link or search can open it.
import { createStore, useStore } from './store'

const current = createStore<string | null>(null)

export const clientWindow = {
  open: (code: string) => current.set(code),
  close: () => current.set(null),
}

/** The code of the client whose window is open. */
export const useClientWindow = () => useStore(current)
