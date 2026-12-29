import { describe, expect, it } from 'vitest'
import { ChangeBook, LiveTracker, directionOf, recordRowChanges } from './flashes'
import { shownFigure } from './numberFormat'

describe('live tracker', () => {
  const view = { tables: 1 }

  it('compares each new data version with the last, once', () => {
    const t = new LiveTracker(600)
    const v1 = [['r1', [100, 5]] as const]
    t.observe(v1, view, ['ltp', 'qty'], v1, 1)
    expect(t.book.size).toBe(0)
    const v2 = [['r1', [101, 5]] as const]
    t.observe(v2, view, ['ltp', 'qty'], v2, 2)
    expect(t.book.last('r1', 'ltp')?.dir).toBe('up')
    expect(t.book.last('r1', 'qty')).toBeUndefined()
    // the same version again records nothing (a second draw of the same data)
    t.observe(v2, view, ['ltp', 'qty'], [['r1', [50, 5]] as const], 3)
    expect(t.book.last('r1', 'ltp')?.at).toBe(2)
  })

  it('starts over when other columns are watched (a column’s format turned its changes on or off)', () => {
    const t = new LiveTracker(600)
    t.observe(1, view, ['mtm'], [['r1', [5]]], 1)
    t.observe(2, view, ['ltp', 'mtm'], [['r1', [1, 6]]], 2)
    expect(t.book.size).toBe(0)
    t.observe(3, view, ['ltp', 'mtm'], [['r1', [1, 4]]], 3)
    expect(t.book.last('r1', 'mtm')?.dir).toBe('down')
    expect(t.book.last('r1', 'ltp')).toBeUndefined()
  })

  it('reads the lines again without comparing when how they read changes, so only new data shows as a change', () => {
    const t = new LiveTracker(600)
    const figures = [1_234_567.89, 1_238_000.01, 5_555_555.55]
    const lines = (f: Parameters<typeof shownFigure>[1], values = figures) => values.map((v, i) => [`r${i}`, [shownFigure(v, f)]] as const)
    const rupees = { tables: 'rupees' }
    t.observe(1, rupees, ['mtm'], lines({ unit: 'rupees', decimals: 2 }), 1)
    // money in lakhs between two ticks: the same data read again, nothing recorded
    const lakhs = { tables: 'lakhs' }
    t.observe(1, lakhs, ['mtm'], lines({ unit: 'lakhs', decimals: 2 }), 2)
    // the next tick, nothing moved
    t.observe(2, lakhs, ['mtm'], lines({ unit: 'lakhs', decimals: 2 }, [...figures]), 3)
    expect(t.book.size).toBe(0)
    // a move the cells show is a change
    t.observe(3, lakhs, ['mtm'], lines({ unit: 'lakhs', decimals: 2 }, [1_300_000, ...figures.slice(1)]), 4)
    expect([t.book.size, t.book.last('r0', 'mtm')?.dir]).toEqual([1, 'up'])
  })

  it('records nothing when new data comes with a new view (fewer decimals, a filter that changed a group total)', () => {
    const t = new LiveTracker(600)
    t.observe(1, { decimals: 2 }, ['mtm'], [['r1', [shownFigure(1234.56, { unit: 'rupees', decimals: 2 })]], ['C1', [500]]], 1)
    t.observe(2, { decimals: 0 }, ['mtm'], [['r1', [shownFigure(1234.56, { unit: 'rupees', decimals: 0 })]], ['C1', [300]]], 2)
    expect(t.book.size).toBe(0)
  })

  it('alternates each cell’s digit with its own changes, however many cells change with it', () => {
    const t = new LiveTracker(600)
    const look = { effect: 'flash', up: 'gain', down: 'loss' } as const
    const marks = (now: number) => [t.book.mark('p1', 'ltp', look, now), t.book.mark('p1', 'mtm', look, now)]
    // a quiet market: one position whose Price and MTM move on every tick
    t.observe(1, view, ['ltp', 'mtm'], [['p1', [100, 10]]], 1000)
    t.observe(2, view, ['ltp', 'mtm'], [['p1', [101, 11]]], 4000)
    const first = marks(4000)
    t.observe(3, view, ['ltp', 'mtm'], [['p1', [102, 12]]], 7000)
    const second = marks(7000)
    t.observe(4, view, ['ltp', 'mtm'], [['p1', [103, 13]]], 10_000)
    expect([first, second, marks(10_000)]).toEqual([
      ['gain-1', 'gain-1'],
      ['gain-0', 'gain-0'],
      ['gain-1', 'gain-1'],
    ])
  })
})

describe('live changes', () => {
  it('reads the direction of the change, not the sign of the value', () => {
    // a loss shrinking is an up tick
    expect(directionOf(-500, -200)).toBe('up')
    expect(directionOf(200, -10)).toBe('down')
    expect(directionOf(5, 5)).toBeNull()
    expect(directionOf(null, 5)).toBeNull()
    expect(directionOf('a', 'b')).toBeNull()
    expect(directionOf(Number.NaN, 1)).toBeNull()
  })

  it('records each moved figure of a replaced row', () => {
    const book = new ChangeBook(600)
    const n = recordRowChanges(book, 'C002', [100, 'x', 7], [90, 'y', 7], [['mtm', 0], ['name', 1], ['qty', 2]], 1000)
    expect(n).toBe(1)
    expect(book.last('C002', 'mtm')).toMatchObject({ dir: 'down', at: 1000 })
    expect(book.last('C002', 'qty')).toBeUndefined()
  })

  it('flashes for a while, keeps the last direction after', () => {
    const book = new ChangeBook(600)
    book.record('r1', 'ltp', 'up', 1000)
    expect(book.flashing('r1', 'ltp', 1500)?.dir).toBe('up')
    expect(book.flashing('r1', 'ltp', 1600)).toBeUndefined()
    expect(book.last('r1', 'ltp')?.dir).toBe('up')
  })

  it('marks a cell while its flash lasts on the clock: a line drawn later does not flash an old change again', () => {
    const book = new ChangeBook(600)
    const flash = { effect: 'flash', up: 'gain', down: 'loss' } as const
    book.record('r1', 'ltp', 'down', 1000)
    expect(book.mark('r1', 'ltp', flash, 1000)).toBe('loss-1')
    expect(book.mark('r1', 'ltp', flash, 1599)).toBe('loss-1')
    // scrolled into view after the flash ended
    expect(book.mark('r1', 'ltp', flash, 5000)).toBeUndefined()
    // a colour kept until the next change does not end
    expect(book.mark('r1', 'ltp', { ...flash, effect: 'stay' }, 5000)).toBe('loss-s')
    expect(book.mark('r9', 'ltp', flash, 1000)).toBeUndefined()
  })

  it('keeps the last move until a second move the same way clears it', () => {
    const book = new ChangeBook(600)
    book.record('r1', 'ltp', 'up', 1)
    expect(book.kept('r1', 'ltp')).toBe('up')
    // the same way again: cleared
    book.record('r1', 'ltp', 'up', 2)
    expect(book.kept('r1', 'ltp')).toBeUndefined()
    // then a move up starts again
    book.record('r1', 'ltp', 'up', 3)
    expect(book.kept('r1', 'ltp')).toBe('up')
    // the other way turns it
    book.record('r1', 'ltp', 'down', 4)
    expect(book.kept('r1', 'ltp')).toBe('down')
    expect(book.kept('r9', 'ltp')).toBeUndefined()
  })

  it('tells two changes of a cell apart, whatever other cells changed between them', () => {
    const book = new ChangeBook(600)
    book.record('r1', 'ltp', 'up', 1000)
    const first = book.last('r1', 'ltp')?.seq
    book.record('r2', 'ltp', 'up', 1050)
    book.record('r1', 'ltp', 'up', 1100)
    expect((book.last('r1', 'ltp')?.seq ?? 0) % 2).not.toBe((first ?? 0) % 2)
  })

  it('forgets the cells of rows that are gone', () => {
    const book = new ChangeBook(600)
    book.record('r1', 'ltp', 'up', 1)
    book.record('r2', 'ltp', 'down', 1)
    book.forgetRows((r) => r === 'r2')
    expect(book.size).toBe(1)
    expect(book.last('r2', 'ltp')?.dir).toBe('down')
  })
})
