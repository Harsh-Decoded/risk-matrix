// Something a small button opens (a column's menu, its filter window, a sub-table's export choices) that is built with
// its first use. A grid with many open sub-tables has hundreds of captions: a closed menu waiting behind each of them
// costs far more to draw than the caption. Until then the button is a plain one that only says what it opens.
import { useState } from 'react'

export type OnUse = {
  /** it was opened before: what it opens stays built, so closing it can hand the focus back to its button */
  used: boolean
  open: boolean
  set: (open: boolean) => void
  /** what the plain button carries until the first use */
  button: { 'aria-haspopup': 'menu' | 'dialog'; 'aria-expanded': false; onClick: () => void }
}

export function useOnUse(opens: 'menu' | 'dialog', onChange?: (open: boolean) => void): OnUse {
  const [state, setState] = useState<'new' | 'open' | 'closed'>('new')
  const set = (open: boolean) => {
    setState(open ? 'open' : 'closed')
    onChange?.(open)
  }
  return { used: state !== 'new', open: state === 'open', set, button: { 'aria-haspopup': opens, 'aria-expanded': false, onClick: () => set(true) } }
}
