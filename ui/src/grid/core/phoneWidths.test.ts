import { describe, expect, it } from 'vitest'
import { atWidths, captionWidth, columnWidth, grown, joinedWidth, nameColumnWidth, nameWidth, twoLines, widestFigures, wordsWidth, type PhoneMeasure } from './phoneWidths'

// every letter 6 px, every digit 7 px, captions 5 px a letter
const px = (per: number) => (text: string) => text.length * per
const m: PhoneMeasure = { cell: (t, figure) => px(figure ? 7 : 6)(t), total: (t, figure) => px(figure ? 8 : 7)(t), head: px(5) }
const col = (o: Partial<Parameters<typeof columnWidth>[0]>) => ({ caption: 15, cells: 35, totals: 0, changing: false, drawn: false, ...o })
const ROOM = 14

describe('widths on a phone', () => {
  it('lays words on two lines at the best break', () => {
    expect(twoLines('Margin shortfall', px(5))).toBe(9 * 5)
    expect(twoLines('NSE and BSE F&O margin', px(1))).toBe(11)
    expect(twoLines('Expired', px(5))).toBe(35)
  })

  it('gives a caption two lines and room for its marks', () => {
    expect(captionWidth('Margin shortfall', 0, m)).toBe(45)
    expect(captionWidth('Margin shortfall', 2, m)).toBe(45 + 24)
  })

  it('takes the widest of the caption, the cells and the totals, and a digit more while the figures change', () => {
    expect(columnWidth(col({ caption: 80 }), 12, m)).toBe(80 + ROOM)
    expect(columnWidth(col({ cells: 63 }), 12, m)).toBe(63 + ROOM)
    expect(columnWidth(col({ totals: 96 }), 12, m)).toBe(96 + ROOM)
    expect(columnWidth(col({ cells: 63, changing: true }), 12, m)).toBe(63 + 7 + ROOM)
    expect(columnWidth(col({ cells: 63, drawn: true }), 12, m)).toBe(63 + 12 + ROOM)
  })

  it('gives long words a limit', () => {
    expect(wordsWidth('x'.repeat(80), 12, m)).toBe(11 * 12)
  })

  it('puts the columns drawn in a figure’s cell beside its own text, each after the gap, in the figures’ face', () => {
    expect(joinedWidth(['1,500'], m)).toBe(5 * 7)
    // a quantity, its lots, and a PAN joined into it too: words in that cell take the figures' face as well
    expect(joinedWidth(['1,500', '20', 'ABCDE1234F'], m)).toBe(5 * 7 + 8 + 2 * 7 + 8 + 10 * 7)
  })

  it('gives the column that names a line its name, a little for the second line, and its share of the screen at most', () => {
    // a contract alone wraps; what else a client's code is called is cut to keep room for the figures
    expect(nameWidth('NIFTY 24500 CE', '', 12, m)).toBe('24500 CE'.length * 6)
    expect(nameWidth('ABC130', 'MR. RAJESH SHAH', 12, m)).toBe(6.5 * 12)
    expect(nameWidth('ABC130', 'SHAH', 12, m)).toBe(36)
    expect(nameWidth('x'.repeat(80), '', 12, m)).toBe(11.5 * 12)
    // a second line never asks for more: a contract pinned beside its client has a column of its own
    expect(nameWidth('ABC130', 'NIFTY 22DEC2026 PE 25750', 12, m)).toBe(6.5 * 12)
    expect(nameColumnWidth(0, 30, 12)).toBe(54 + ROOM)
    expect(nameColumnWidth(100, 30, 12)).toBe(100 + ROOM)
    // a long caption is cut sooner than the figures' room
    expect(nameColumnWidth(100, 400, 12)).toBe(138 + ROOM)
  })

  it('looks at both ends of a figure column, and at each unit of short money between them', () => {
    expect(widestFigures(-5, 120, 'rupees')).toEqual([-5, 120])
    expect(widestFigures(0, 2_00_00_000, 'short')).toEqual([0, 2_00_00_000, 999.99, 99_990, 9_999_000])
    expect(widestFigures(-2_000, 500, 'short')).toEqual([-2_000, 500, -999.99])
    // the widest of each step follows the decimals shown: 99 K, not 99.99 K, at none
    expect(widestFigures(0, 2_00_00_000, 'short', 0)).toEqual([0, 2_00_00_000, 999, 99_000, 99_00_000])
  })

  it('only grow, and stay the same object while nothing does', () => {
    const had = new Map([['mtm', 80], ['qty', 40]])
    expect(grown(had, new Map([['mtm', 70], ['qty', 40]]))).toBe(had)
    const next = grown(had, new Map([['mtm', 90], ['margin', 60]]))
    expect([...next]).toEqual([['mtm', 90], ['qty', 40], ['margin', 60]])
    expect(had.get('mtm')).toBe(80)
  })

  it('leave out a column that has shown nothing yet, never the first one (it names the line) or an action column', () => {
    const cols = [{ id: 'name', width: 1, locked: null }, { id: 'mtm', width: 1, locked: null }, { id: 'margin', width: 1, locked: null }, { id: 'act', width: 30, locked: 'end' }]
    expect(atWidths(cols, undefined).map((c) => c.id)).toEqual(['name', 'act'])
    const known = { of: cols, by: m, widths: new Map([['name', 80], ['mtm', 90]]) }
    expect(atWidths(cols, known).map((c) => [c.id, c.width])).toEqual([['name', 80], ['mtm', 90], ['act', 30]])
    // widths of another arrangement say nothing about this one
    expect(atWidths([...cols], known).map((c) => c.id)).toEqual(['name', 'act'])
  })
})
