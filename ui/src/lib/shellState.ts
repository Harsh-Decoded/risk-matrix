// Which of the shell's sheets and dialogs is open, in this browser tab.
import { createStore, useStore } from './store'

type Overlay = 'search' | 'shortcuts' | 'appearance' | null

const store = createStore<Overlay>(null)

export const overlay = {
  open: (which: Overlay) => store.set(which),
  close: () => store.set(null),
}

/** Whether this one is open, and what its own open and close do. */
export function useOverlay(which: NonNullable<Overlay>) {
  return { open: useStore(store) === which, onOpenChange: (open: boolean) => store.set(open ? which : null) }
}
