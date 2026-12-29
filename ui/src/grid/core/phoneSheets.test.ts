import { describe, expect, it } from 'vitest'
import { outlived } from './phoneSheets'

const closed = { tool: null, column: { open: false }, line: { key: '', open: false } }
const lines: ReadonlyMap<string, number> = new Map([['C1', 0]])

describe('a sheet of the phone’s grid', () => {
  it('closes when the grid leaves the phone’s layout, so it does not open by itself when the screen narrows again', () => {
    expect(outlived({ ...closed, tool: 'filter' }, false, lines)).toBe(true)
    expect(outlived({ ...closed, column: { open: true } }, false, lines)).toBe(true)
    expect(outlived({ ...closed, line: { key: 'C1', open: true } }, false, lines)).toBe(true)
    expect(outlived({ ...closed, tool: 'filter' }, true, lines)).toBe(false)
    // nothing open: nothing to close, so the grid is not drawn again
    expect(outlived(closed, false, lines)).toBe(false)
  })

  it('of a line closes when the line leaves the list (squared off, filtered out)', () => {
    expect(outlived({ ...closed, line: { key: 'C1', open: true } }, true, lines)).toBe(false)
    expect(outlived({ ...closed, line: { key: 'C2', open: true } }, true, lines)).toBe(true)
    // a closed sheet keeps the line it was about while it slides away
    expect(outlived({ ...closed, line: { key: 'C2', open: false } }, true, lines)).toBe(false)
  })
})
