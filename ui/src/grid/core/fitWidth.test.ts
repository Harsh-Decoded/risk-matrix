import { describe, expect, it } from 'vitest'
import { captionRoom, cellRoom, fitWidth, type FitInput, type TextFit } from './fitWidth'

// a letter is 10 px wide, a totals letter 11, a caption letter 8; the header cell holds 50 px more, a cell 16
const ROOM = 16
const m: TextFit = { caption: (t) => t.length * 8 + 50, head: (t) => t.length * 8, cell: (t) => t.length * 10, total: (t) => t.length * 11, room: ROOM }
const col = (x: Partial<FitInput>): FitInput => ({ caption: 'MTM', figure: true, lines: [], totals: [], drawn: 0, changing: false, ...x })

describe('fit width', () => {
  it('is at least the caption’s', () => {
    expect(fitWidth(col({ lines: [{ text: '1' }] }), m)).toBe(74)
  })

  it('takes the widest line, whether it is in view or not', () => {
    expect(fitWidth(col({ lines: [{ text: '5' }, { text: '10,22,189' }, { text: '-1' }] }), m)).toBe(90 + ROOM)
  })

  it('takes a total wider than every line, with the word that stands before it', () => {
    const lines = [{ text: '5,000' }]
    expect(fitWidth(col({ lines, totals: [{ text: '1,23,45,678' }] }), m)).toBe(121 + ROOM)
    expect(fitWidth(col({ lines, totals: [{ text: '1,23,45,678', word: 'Max' }] }), m)).toBe(40 + 121 + ROOM)
  })

  it('takes the label of a totals line in a word column', () => {
    expect(fitWidth(col({ caption: 'Family', figure: false, lines: [{ text: 'F-APM' }], totals: [{ text: 'Total, 1,241 rows', label: true }] }), m)).toBe(17 * 11 + ROOM)
  })

  it('counts what is drawn before a line’s text, and the cells in view as drawn', () => {
    expect(fitWidth(col({ caption: 'C', figure: false, lines: [{ text: 'ABCDEFGH', before: 18 }, { text: 'ABCDEFGH' }] }), m)).toBe(18 + 80 + ROOM)
    expect(fitWidth(col({ lines: [{ text: '5' }], drawn: 140 }), m)).toBe(140)
  })

  it('leaves room for one more digit where the figures change', () => {
    const lines = [{ text: '10,22,189' }]
    expect(fitWidth(col({ lines, changing: true }), m)).toBe(fitWidth(col({ lines }), m) + 20)
  })

  it('gives a cell the room its measures hold beside the text', () => {
    expect(fitWidth(col({ lines: [{ text: '10,22,189' }] }), { ...m, room: 19 })).toBe(90 + 19)
  })
})

describe('room beside the text', () => {
  it('grows with the UI scale: paddings follow the root’s font size, the sort mark the text', () => {
    // 100 %: the same as the fixed room before (54 for a caption with a 6 px sort mark, 16 for a cell)
    expect(captionRoom(16, 6)).toBe(54)
    expect(cellRoom(16)).toBe(16)
    // 125 %: 7.5 + 45 + 5 px of paddings and gap, the larger mark, the rule and 1 to spare
    expect(captionRoom(20, 7.5)).toBe(67)
    expect(cellRoom(20)).toBe(19)
    expect(cellRoom(14.4)).toBe(15)
  })
})
