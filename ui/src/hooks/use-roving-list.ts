// Arrow-key navigation for a list: Tab enters the list once (roving tabindex: one item is tabbable, the rest -1),
// Up / Down move, Home / End jump, a letter jumps to the next item whose name starts with it. Items are the elements
// matching `item` that are shown; disabled ones stay in the list, so the keyboard reaches them and hears why.
import { useEffect, type KeyboardEvent, type RefObject } from 'react'

/** The page list's items: menu buttons and the rail's group buttons. */
export const NAV_ITEMS = '[data-sidebar="menu-button"], [data-nav-item]'

const visible = (el: HTMLElement) => el.checkVisibility?.() ?? el.offsetParent !== null

/** Where an arrow key moves from item `at` of `count`; null for any other key. */
export function stepTo(key: string, at: number, count: number): number | null {
  switch (key) {
    case 'ArrowDown':
      return Math.min(count - 1, at + 1)
    case 'ArrowUp':
      return Math.max(0, at - 1)
    case 'Home':
      return 0
    case 'End':
      return count - 1
    default:
      return null
  }
}

/** An item's name for the letter jump: its own label, else the elements that name it (a check box's label), else its text. */
function nameOf(el: HTMLElement): string {
  const doc = el.ownerDocument
  const byIds = (el.getAttribute('aria-labelledby') ?? '')
    .split(/\s+/)
    .map((id) => (id ? doc.getElementById(id)?.textContent : ''))
    .join(' ')
  const named = el.getAttribute('aria-label') || byIds.trim() || (el.id && doc.querySelector(`label[for="${CSS.escape(el.id)}"]`)?.textContent)
  return (named || el.textContent || '').trim().toLowerCase()
}

export function useRovingList(ref: RefObject<HTMLElement | null>, item: string = NAV_ITEMS) {
  useEffect(() => {
    const root = ref.current
    if (!root) return
    const items = () => [...root.querySelectorAll<HTMLElement>(item)].filter(visible)
    /** Exactly one item takes Tab: the focused one, else the current one (page or its group), else the first. */
    const settle = (keep?: HTMLElement) => {
      const list = items()
      if (!list.length) return
      const current =
        (keep && list.includes(keep) ? keep : undefined) ??
        list.find((el) => el.hasAttribute('data-roving-current')) ??
        list.find((el) => ['true', ''].includes(el.getAttribute('data-active') ?? 'no')) ??
        list[0]!
      for (const el of root.querySelectorAll<HTMLElement>('[data-roving-current]')) el.removeAttribute('data-roving-current')
      current.setAttribute('data-roving-current', '')
      for (const el of list) el.tabIndex = el === current ? 0 : -1
    }
    settle()
    // the items change (the role's pages, a search narrowing the list): keep one tabbable item
    const mo = new MutationObserver(() => settle(document.activeElement as HTMLElement))
    mo.observe(root, { childList: true, subtree: true })
    const onFocus = (e: FocusEvent) => settle(e.target as HTMLElement)
    root.addEventListener('focusin', onFocus)
    return () => {
      mo.disconnect()
      root.removeEventListener('focusin', onFocus)
    }
  }, [ref, item])

  return (e: KeyboardEvent<HTMLElement>) => {
    const root = ref.current
    const el = document.activeElement as HTMLElement | null
    if (!root || !el || !root.contains(el) || !el.matches(item)) return
    const list = [...root.querySelectorAll<HTMLElement>(item)].filter(visible)
    const at = list.indexOf(el)
    const focus = (t: HTMLElement | undefined) => {
      if (!t) return
      e.preventDefault()
      e.stopPropagation()
      t.focus()
    }
    const to = stepTo(e.key, at, list.length)
    if (to !== null) return focus(list[to])
    if (e.key.length === 1 && /\S/.test(e.key) && !e.ctrlKey && !e.altKey && !e.metaKey) {
      const k = e.key.toLowerCase()
      return focus([...list.slice(at + 1), ...list.slice(0, at)].find((x) => nameOf(x).startsWith(k)))
    }
  }
}
