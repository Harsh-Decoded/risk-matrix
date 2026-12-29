// The screen a long scrolled list is drawn on, shared by the grid and the long lists of its sheets. The browser scrolls on its own
// thread, ahead of the page: lines that move with its scroll leave a blank band until the page has drawn the next ones.
// So the lines stand on a screen that stays put in the scroller and are moved by the scroll position they were drawn
// for: at worst a frame late, never missing. Only the lines in the window are drawn in the scroll's own frame, the spare
// ones around it once that frame is on screen (core/drawnLines).
import { useCallback, useDeferredValue, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { drawnLines } from '../core/drawnLines'
import { windowOf, type Offsets } from '../core/offsets'

/** The scroller's window: how far it is scrolled (`left` in steps of LEFT_STEP) and its size. */
type View = { top: number; left: number; w: number; h: number }

/**
 * px of sideways scroll that keep the same columns drawn: every line draws again when its columns change, so they change
 * once per step, not at every column that passes the edge.
 */
export const LEFT_STEP = 160
const leftStep = (px: number) => Math.floor(Math.max(0, px) / LEFT_STEP) * LEFT_STEP

/**
 * The window over a list of lines at `offsets`, in a scroller whose first `head` and last `foot` px are covered by what
 * stays in place there. `line` = the least height of the window (a scroller not laid out yet).
 */
export function useScreen({ offsets, head = 0, foot = 0, line }: { offsets: Offsets; head?: number; foot?: number; line: number }) {
  const ref = useRef<HTMLDivElement>(null)
  const [view, setView] = useState<View>({ top: 0, left: 0, w: 800, h: 400 })
  useLayoutEffect(() => {
    const el = ref.current
    if (!el || typeof ResizeObserver === 'undefined') return
    const measure = () => setView((v) => ({ ...v, w: el.clientWidth, h: el.clientHeight }))
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    measure()
    return () => ro.disconnect()
  }, [])
  /** Takes the scroll position as it is now (a place set by hand, in a layout effect). */
  const read = useCallback(() => {
    const el = ref.current
    if (!el) return
    const top = el.scrollTop
    const left = leftStep(el.scrollLeft)
    setView((v) => (v.top === top && v.left === left ? v : { ...v, top, left }))
  }, [])
  // the window is drawn in the scroll's own frame, before the browser paints the scrolled content
  const onScroll = () => flushSync(read)
  const room = Math.max(0, view.h - head - foot)
  const win = windowOf(offsets, view.top, Math.max(line, room))
  // the window and the columns of the last background draw: behind while the list scrolls, the same once it rests
  const restedFirst = useDeferredValue(win.first)
  const restedLast = useDeferredValue(win.last)
  const restedLeft = useDeferredValue(view.left)
  const { first, last } = drawnLines(win, { first: restedFirst, last: restedLast }, offsets.count)
  return {
    ref,
    view,
    read,
    onScroll,
    /** px of the window the lines show through */
    room,
    /** the lines to draw */
    first,
    last,
    /** the sideways place a drawn line takes: the lines in the window follow at once, the spare ones in the background */
    leftOf: (i: number) => (i >= win.first && i <= win.last ? view.left : restedLeft),
  }
}

/** The screen itself, `top` px under the scroller's top edge: the lines (each at its place in the list), `over` them what stays. */
export function Screen({ top = 0, offsets, room, shift, over, children }: { top?: number; offsets: Offsets; room: number; /** the scroll position the lines were drawn for */ shift: number; over?: ReactNode; children: ReactNode }) {
  return (
    <div className="sticky overflow-y-clip" style={{ top, height: Math.min(offsets.total, room) }}>
      <div style={{ transform: `translateY(${-shift}px)` }}>{children}</div>
      {over}
    </div>
  )
}
