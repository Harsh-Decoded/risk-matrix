/** Moves the focus to the next or previous part of the window: top bar, page list, the page, status bar, messages. */
export function cycleRegion(dir: 1 | -1) {
  const visible = (el: HTMLElement) => el.checkVisibility()
  const regions = [...document.querySelectorAll<HTMLElement>('[data-region]')].filter(visible)
  if (!regions.length) return
  const at = regions.findIndex((r) => r.contains(document.activeElement))
  const next = regions[(at + dir + regions.length) % regions.length]!
  // the part's current item first (active page, selected tab), else its first control
  const pick = (sel: string) => [...next.querySelectorAll<HTMLElement>(sel)].find((el) => visible(el) && !el.hasAttribute('disabled'))
  const target =
    pick('[data-region-focus], [role="tab"][aria-selected="true"], [data-active="true"]') ??
    pick('button, [href], input, [tabindex]:not([tabindex="-1"])')
  if (target) target.focus()
  else {
    next.tabIndex = -1
    next.focus()
  }
}
