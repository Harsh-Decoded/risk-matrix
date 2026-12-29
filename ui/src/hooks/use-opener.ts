// Where focus goes when a dialog closes: Esc closes it and returns to what opened it. Base UI
// returns focus to a Dialog.Trigger by itself; a dialog opened from a toolbar button, a row menu or a shortcut (Ctrl S)
// has no trigger, so this keeps the element that held focus when `open` turned true and hands it to `finalFocus`.
// Read while rendering, before the dialog mounts and takes focus.
import { useState } from 'react'

const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]):not([hidden]), [tabindex]:not([tabindex="-1"])'

type Opener = { open: boolean; el: HTMLElement | null; host: HTMLElement | null }

export function useOpener(open: boolean): () => HTMLElement | boolean {
  const [state, setState] = useState<Opener>({ open: false, el: null, host: null })
  if (open !== state.open) {
    const el = open ? (document.activeElement as HTMLElement | null) : state.el
    // the dialog the opener sits in (a confirm opened from a dialog's own button), kept for when the opener goes
    const host = open ? (el?.closest<HTMLElement>('[role=dialog]') ?? null) : state.host
    setState({ open, el, host })
  }
  const { el, host } = state
  // an opener that is gone (a confirm's Apply button replaced by the results it started): the first control of the
  // dialog it sat in, else Base UI's default
  return () => {
    if (el && el.isConnected && el !== document.body) return el
    if (host && host.isConnected) return host.querySelector<HTMLElement>(FOCUSABLE) ?? host
    return true
  }
}
