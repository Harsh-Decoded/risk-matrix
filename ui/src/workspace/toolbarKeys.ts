// The page toolbar's arrow keys (ARIA toolbar), as pure rules: which elements of the row the arrows stop on, which keys
// a control keeps for itself, and where a key goes. PageToolbar.tsx reads the elements; this file only decides.

/** What the toolbar reads off one focusable-looking element of its row. */
export type Candidate = {
  /** `:disabled` (a disabled button or input, or one inside a disabled fieldset) */
  disabled: boolean
  /** the element's `tabIndex`: below 0 = taken out of the Tab order (a Select's hidden form input, a tab not picked) */
  tabIndex: number
  /** drawn on screen (a `hidden` file input is not) */
  rendered: boolean
  /** inside `aria-hidden="true"` or `inert` */
  hidden: boolean
}

/**
 * The arrows stop exactly where Tab does: an enabled, drawn element in the Tab order. A composite (a tab list, a toggle
 * group) is one stop, its picked item; a Base UI Select's hidden form input and a hidden file input are none.
 */
export const isStop = (c: Candidate): boolean => !c.disabled && c.rendered && !c.hidden && c.tabIndex >= 0

/**
 * Input types whose caret moves with Left / Right / Home / End (a search box, an Audit log picker). A date box is not
 * one: its parts take typing, Up / Down and Tab, and the arrows go on along the toolbar as before.
 */
const TEXT_BOXES = new Set(['text', 'search', 'email', 'url', 'tel', 'password', 'number'])

/** A control that keeps Left / Right / Home / End for its caret (a text box, an editable region); the toolbar leaves them. */
export function keepsArrows(t: { tag: string; type?: string | null; editable?: boolean }): boolean {
  if (t.editable || t.tag === 'TEXTAREA') return true
  return t.tag === 'INPUT' && TEXT_BOXES.has((t.type || 'text').toLowerCase())
}

/** The keys the toolbar moves focus with. */
export const isToolbarKey = (key: string): boolean => key === 'ArrowLeft' || key === 'ArrowRight' || key === 'Home' || key === 'End'

/**
 * Where a key moves focus in a row of `count` stops from stop `at` (-1 = from none of them): Left / Right step and
 * wrap, Home / End jump to the ends; null = not a toolbar key (or no stops).
 */
export function nextStop(key: string, at: number, count: number): number | null {
  if (count <= 0) return null
  switch (key) {
    case 'Home':
      return 0
    case 'End':
      return count - 1
    case 'ArrowRight':
      return at < 0 ? 0 : (at + 1) % count
    case 'ArrowLeft':
      return at < 0 ? count - 1 : (at - 1 + count) % count
    default:
      return null
  }
}
