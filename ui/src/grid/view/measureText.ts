// Text widths at the faces and sizes the grid draws with now: captions (semi-bold, a little smaller than the cells),
// cells, and totals (semi-bold), figures in the figure face. And the natural width of the cells a column draws right
// now, whatever a page puts in them (a badge, a pencil, a joined name).
import { useSyncExternalStore } from 'react'
import { captionRoom, cellRoom, type TextFit } from '../core/fitWidth'
import { HEAD_TEXT } from '../core/sizes'
import { SORT_GLYPH } from './look'

/** the sort mark's size against the cell text (look.ts SORT_ARROW) */
const SORT_MARK = 0.7

let ctx: CanvasRenderingContext2D | null | undefined
/** widths measured so far, per faces and size (Appearance switches back and forth; every draw asks for its captions) */
const known = new Map<string, Map<string, number>>()

/** The measures for cell text of `px` pixels; `faces` names the faces drawn with, so new ones measure again. */
export function textFit(px: number, faces: string): TextFit {
  if (ctx === undefined) ctx = typeof document === 'undefined' ? null : document.createElement('canvas').getContext('2d')
  const css = typeof document === 'undefined' ? null : getComputedStyle(document.documentElement)
  const sans = css?.getPropertyValue('--font-sans').trim() || 'sans-serif'
  const mono = css?.getPropertyValue('--font-mono').trim() || 'monospace'
  const key = `${faces}|${px}`
  let seen = known.get(key)
  if (!seen) known.set(key, (seen = new Map()))
  const widths = seen
  const width = (text: string, weight: number, size: number, figure: boolean): number => {
    if (!ctx) return text.length * size * 0.62
    // figures are drawn with digits of one width, which a canvas does not do by itself: 0 is the widest
    const t = figure ? text.replace(/\d/g, '0') : text
    const id = `${weight}|${size}|${figure ? 1 : 0}|${t}`
    let w = widths.get(id)
    if (w === undefined) {
      ctx.font = `${weight} ${size}px ${figure ? mono : sans}`
      widths.set(id, (w = ctx.measureText(t).width))
    }
    return w
  }
  const head = (text: string) => width(text, 600, px * HEAD_TEXT, false)
  // paddings follow the UI scale (the root's font size), the sort mark, in the header's weight, the text size
  const rem = Number.parseFloat(css?.fontSize ?? '') || 16
  const mark = Math.max(width(SORT_GLYPH.asc, 600, px * SORT_MARK, false), width(SORT_GLYPH.desc, 600, px * SORT_MARK, false))
  const headRoom = captionRoom(rem, mark)
  return {
    caption: (text) => Math.ceil(head(text) + headRoom),
    head,
    cell: (text, figure) => width(text, 400, px, figure),
    total: (text, figure) => width(text, 600, px, figure),
    room: cellRoom(rem),
  }
}

/** Counts the fonts that have come in: text measured before its font was there is measured again after. */
let loads = 0
const onLoads = new Set<() => void>()
if (typeof document !== 'undefined')
  document.fonts?.addEventListener('loadingdone', () => {
    loads++
    for (const f of onLoads) f()
  })
export const useFontLoads = () =>
  useSyncExternalStore(
    (f) => {
      onLoads.add(f)
      return () => onLoads.delete(f)
    },
    () => loads,
  )

/**
 * The widest of the cells a column draws now (its lines and totals in view), each at its natural width: copies laid out
 * off screen, because a drawn cell is only as wide as its column.
 */
export function drawnWidth(grid: Element | null, table: number, col: string): number {
  const cells = grid?.querySelectorAll<HTMLElement>(`[data-t="${table}"]>[data-c="${CSS.escape(col)}"]`)
  if (!cells?.length) return 0
  const box = document.createElement('div')
  box.style.cssText = 'position:absolute;top:0;left:0;visibility:hidden;pointer-events:none'
  for (const cell of cells) {
    const copy = cell.cloneNode(true) as HTMLElement
    copy.style.cssText = 'position:static;width:max-content'
    box.appendChild(copy)
  }
  document.body.appendChild(box)
  let w = 0
  for (const copy of box.children) w = Math.max(w, copy.getBoundingClientRect().width)
  box.remove()
  return Math.ceil(w)
}
