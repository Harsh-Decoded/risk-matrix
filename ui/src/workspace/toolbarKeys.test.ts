import { describe, expect, it } from 'vitest'
import { isStop, isToolbarKey, keepsArrows, nextStop } from './toolbarKeys'

const el = (over: Partial<Parameters<typeof isStop>[0]> = {}) => ({ disabled: false, tabIndex: 0, rendered: true, hidden: false, ...over })

describe('toolbar stops', () => {
  it('stops where Tab does', () => {
    expect(isStop(el())).toBe(true)
    // a Base UI Select's form input sits right after its trigger: tabindex -1, aria-hidden
    expect(isStop(el({ tabIndex: -1, hidden: true }))).toBe(false)
    // a composite's items that are not picked (a tab list, a toggle group)
    expect(isStop(el({ tabIndex: -1 }))).toBe(false)
    // a file picker's `hidden` input
    expect(isStop(el({ rendered: false }))).toBe(false)
    expect(isStop(el({ disabled: true }))).toBe(false)
  })

  it('leaves Left / Right / Home / End to text boxes, for their caret', () => {
    expect(keepsArrows({ tag: 'INPUT', type: 'text' })).toBe(true)
    expect(keepsArrows({ tag: 'INPUT', type: null })).toBe(true)
    expect(keepsArrows({ tag: 'INPUT', type: 'Search' })).toBe(true)
    expect(keepsArrows({ tag: 'TEXTAREA' })).toBe(true)
    expect(keepsArrows({ tag: 'DIV', editable: true })).toBe(true)
    // a date box, a Select trigger, a toggle, a checkbox: the arrows move on along the toolbar
    expect(keepsArrows({ tag: 'INPUT', type: 'date' })).toBe(false)
    expect(keepsArrows({ tag: 'BUTTON', type: 'button' })).toBe(false)
    expect(keepsArrows({ tag: 'INPUT', type: 'checkbox' })).toBe(false)
  })

  it('moves focus only with Left / Right / Home / End', () => {
    expect(['ArrowLeft', 'ArrowRight', 'Home', 'End'].every(isToolbarKey)).toBe(true)
    expect(['ArrowUp', 'ArrowDown', 'Tab', 'Enter', ' ', 'a'].some(isToolbarKey)).toBe(false)
  })

  it('steps and wraps with Left / Right, jumps with Home / End', () => {
    expect([nextStop('ArrowRight', 0, 3), nextStop('ArrowRight', 2, 3), nextStop('ArrowLeft', 0, 3), nextStop('ArrowLeft', 2, 3)]).toEqual([1, 0, 2, 1])
    expect([nextStop('Home', 2, 3), nextStop('End', 0, 3)]).toEqual([0, 2])
    // from no stop: Right enters at the start, Left at the end
    expect([nextStop('ArrowRight', -1, 3), nextStop('ArrowLeft', -1, 3)]).toEqual([0, 2])
    expect([nextStop('ArrowDown', 0, 3), nextStop('ArrowRight', 0, 0)]).toEqual([null, null])
  })
})
