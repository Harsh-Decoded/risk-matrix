import type { KeyboardEvent, MouseEvent } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { captionRightClick, headerKeys } from './HeaderLane'

const call = () => vi.fn<() => void>()

describe('a right-click on a caption', () => {
  const inside = { place: 'the caption' }
  const portalled = { place: 'the funnel’s search box, drawn elsewhere' }
  const click = (target: object) => {
    const e = { currentTarget: { contains: (n: unknown) => n === inside }, target, preventDefault: call(), stopPropagation: call() }
    return e as typeof e & MouseEvent<HTMLElement>
  }

  it('opens the column menu instead of the browser’s', () => {
    const e = click(inside)
    const open = call()
    captionRightClick(e, true, open)
    expect(open).toHaveBeenCalledOnce()
    expect(e.preventDefault).toHaveBeenCalled()
  })

  it('keeps the browser’s own menu (Paste) inside a window the caption opened, and no grid menu takes it', () => {
    const e = click(portalled)
    const open = call()
    captionRightClick(e, true, open)
    expect(open).not.toHaveBeenCalled()
    expect(e.preventDefault).not.toHaveBeenCalled()
    expect(e.stopPropagation).toHaveBeenCalled()
  })

  it('does nothing on a column that is never arranged', () => {
    const e = click(inside)
    const open = call()
    captionRightClick(e, false, open)
    expect(open).not.toHaveBeenCalled()
    expect(e.preventDefault).not.toHaveBeenCalled()
  })
})

describe('keys between a header’s stops', () => {
  const stop = (name: string) => ({ name, focus: call(), scrollIntoView: call() })
  const stops = [stop('caption 1'), stop('funnel 1'), stop('caption 2')]
  const press = (key: string, target: object) => {
    const e = { key, altKey: false, target, currentTarget: { querySelectorAll: () => stops }, preventDefault: call() }
    return e as typeof e & KeyboardEvent<HTMLDivElement>
  }

  it('moves to the stop beside and has its column brought out from under the pinned captions', () => {
    const reveal = vi.fn<(stop: HTMLElement) => void>()
    const e = press('ArrowLeft', stops[2]!)
    headerKeys(e, undefined, reveal)
    expect(stops[1]!.focus).toHaveBeenCalled()
    expect(reveal).toHaveBeenCalledWith(stops[1])
    expect(e.preventDefault).toHaveBeenCalled()
  })

  it('goes back to the rows on Down', () => {
    const leave = call()
    const e = press('ArrowDown', stops[0]!)
    headerKeys(e, leave)
    expect(leave).toHaveBeenCalledOnce()
    expect(e.preventDefault).toHaveBeenCalled()
  })

  it('leaves the keys of a window a caption opened to that window', () => {
    const leave = call()
    const e = press('ArrowDown', { place: 'the column menu' })
    headerKeys(e, leave)
    expect(leave).not.toHaveBeenCalled()
    expect(e.preventDefault).not.toHaveBeenCalled()
  })
})
