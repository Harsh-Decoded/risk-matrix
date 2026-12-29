// Page toolbar: one row above each page where the page puts its own actions, in the same
// place on every page. Pages render <PageToolbar> anywhere; it portals into that row. Keyboard (ARIA toolbar): Tab
// reaches the row once, Left / Right / Home / End move between its controls. F5 presses the active page's button marked
// data-action="refresh".
import { createContext, useContext, type KeyboardEvent, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { isStop, isToolbarKey, keepsArrows, nextStop } from './toolbarKeys'

export const ToolbarSlot = createContext<HTMLElement | null>(null)

export function PageToolbar({ children }: { children: ReactNode }) {
  const el = useContext(ToolbarSlot)
  // the handler sits on a layout-neutral wrapper inside the portal: React passes a portal's events up the page's own
  // tree, so a handler on the row element itself never ran; here it runs after a control's own keys (a toggle group's
  // arrows). Its children keep their width (the row scrolls sideways instead).
  return el
    ? createPortal(
        // not a control of its own: the row around it is the toolbar (role="toolbar"); this only routes its arrow keys
        // oxlint-disable-next-line jsx-a11y/no-static-element-interactions
        <div className="contents *:shrink-0" onKeyDown={onToolbarKey}>
          {children}
        </div>,
        el,
      )
    : null
}

/** The row's stops (toolbarKeys.ts `isStop`): what Tab reaches, in order. */
const stops = (row: HTMLElement) =>
  [...row.querySelectorAll<HTMLElement>('button, [href], input, select, textarea, [tabindex]')].filter((el) =>
    isStop({
      disabled: el.matches(':disabled'),
      tabIndex: el.tabIndex,
      rendered: el.checkVisibility?.() ?? el.getClientRects().length > 0,
      hidden: !!el.closest('[aria-hidden="true"], [inert]'),
    }),
  )

/** Roving focus inside the toolbar row. */
export function onToolbarKey(e: KeyboardEvent<HTMLElement>) {
  // a composite inside the row (a tab list, a toggle group) moved focus itself already
  if (e.defaultPrevented || !isToolbarKey(e.key)) return
  const target = e.target as HTMLElement
  // a popup the row opened (a Select's list, a menu) is portalled outside the row, but React still passes its keys up
  // through here: they are the popup's own
  if (!e.currentTarget.contains(target)) return
  // a text box keeps Left / Right / Home / End for its caret
  if (keepsArrows({ tag: target.tagName, type: target.getAttribute('type'), editable: target.isContentEditable })) return
  const list = stops(e.currentTarget)
  const next = nextStop(e.key, list.indexOf(document.activeElement as HTMLElement), list.length)
  if (next === null) return
  e.preventDefault()
  list[next]?.focus()
}

/** The refresh button of the page on screen (F5). */
export function activeRefresh(): HTMLElement | null {
  return document.querySelector<HTMLElement>('[data-region="page"] [data-action="refresh"]')
}
