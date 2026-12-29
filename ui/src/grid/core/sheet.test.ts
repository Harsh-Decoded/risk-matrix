import { describe, expect, it } from 'vitest'
import type { DraftColumn } from './columnDraft'
import { applyColumns, clearFilters, defaultSheet, setFilter, setSort, MODE_WORDS, sanitizeSheet, setFormulas, setRank, setWidths, SUB_MODES, tableLayout, type SheetBody } from './sheet'

const col = (id: string, p: Partial<DraftColumn> = {}): DraftColumn => ({ id, caption: id, formula: false, visible: true, fixed: false, join: false, ...p })

describe('sheets', () => {
  it('applies the Columns dialog to one table only: order, and the columns whose state changed', () => {
    const base = [col('a'), col('b'), col('c', { visible: false })]
    const draft = [col('b', { join: true }), col('a', { fixed: true }), col('c', { visible: false })]
    const out = applyColumns(defaultSheet(), 'level.client', base, draft)
    expect(tableLayout(out, 'level.client')).toEqual({
      columns: [
        { id: 'b', visible: true, pinned: false, join: true },
        { id: 'a', visible: true, pinned: true, join: false },
      ],
      order: ['b', 'a', 'c'],
    })
    expect(tableLayout(out, 'rows')).toEqual({})
  })

  it('writes no order when the dialog kept it', () => {
    const base = [col('a'), col('b')]
    const out = applyColumns(defaultSheet(), 'rows', base, [col('a', { visible: false }), col('b')])
    expect(tableLayout(out, 'rows').order).toBeUndefined()
  })

  it('keeps a stored join and drops a malformed one', () => {
    const body = sanitizeSheet({ v: 2, levels: [], sub: 'bands', tables: { rows: { columns: [{ id: 'name', join: false }, { id: 'mtm', join: 'yes' }] } } }, new Set(), () => true)
    expect(tableLayout(body, 'rows').columns).toEqual([{ id: 'name', join: false }, { id: 'mtm' }])
  })

  it('sets several widths of one table at once, keeping what else the columns hold', () => {
    const out = setWidths({ ...defaultSheet(), tables: { rows: { columns: [{ id: 'mtm', pinned: true }] } } }, 'rows', new Map([['mtm', 120], ['margin', 90]]))
    expect(tableLayout(out, 'rows').columns).toEqual([{ id: 'mtm', pinned: true, width: 120 }, { id: 'margin', width: 90 }])
  })

  it('a formula column that is deleted leaves nothing behind, above all no filter that hides every row', () => {
    const f = { id: 'f_x', caption: 'X', expr: '[MTM]' }
    const g = { id: 'f_y', caption: 'Y', expr: '[MTM]' }
    const cond = (field: string) => ({ field, op: 'gt' as const, value: 5 })
    const sheet: SheetBody = {
      ...defaultSheet(),
      formulas: [f, g],
      tables: {
        rows: { order: ['f_x', 'mtm', 'f_y'], columns: [{ id: 'f_x', width: 90 }, { id: 'f_y', width: 80 }], sorting: [{ id: 'f_x', desc: true }], filter: { join: 'and', items: [cond('f_x'), cond('mtm')] } },
        'level.client': { ranks: [{ field: 'f_x', dir: 'top', n: 3 }] },
      },
    }
    const out = setFormulas(sheet, [g])
    expect(out.formulas).toEqual([g])
    expect(tableLayout(out, 'rows')).toEqual({ order: ['mtm', 'f_y'], columns: [{ id: 'f_y', width: 80 }], sorting: [], filter: { join: 'and', items: [cond('mtm')] } })
    expect(tableLayout(out, 'level.client')).toEqual({})
    // adding one changes no table
    expect(setFormulas(sheet, [f, g, { ...f, id: 'f_z' }]).tables).toBe(sheet.tables)
  })

  it('lets a formula column be a level: kept when read back, gone with the formula', () => {
    const f = { id: 'f_x', caption: 'X', expr: '[MTM] * 2' }
    const stored = { ...defaultSheet(), levels: ['client', 'f_x', 'f_gone'], formulas: [f], tables: { 'level.f_x': { sorting: [{ id: 'key', desc: false }] } } }
    const read = sanitizeSheet(stored, new Set(['client']), () => true)
    // a formula of the body's own is a level like a column of the screen; one that is not in the body is dropped
    expect(read.levels).toEqual(['client', 'f_x'])
    const out = setFormulas(read, [])
    expect(out.levels).toEqual(['client'])
    expect(out.tables).not.toHaveProperty('level.f_x')
    expect(out.formulas).toBeUndefined()
  })

  it('keeps one top / bottom N per column, and drops malformed ones', () => {
    let body = setRank(defaultSheet(), 'rows', 'mtm', { dir: 'top', n: 10 })
    body = setRank(body, 'rows', 'mtm', { dir: 'bottom', n: 5 })
    expect(tableLayout(body, 'rows').ranks).toEqual([{ field: 'mtm', dir: 'bottom', n: 5 }])
    expect(tableLayout(setRank(body, 'rows', 'mtm', null), 'rows').ranks).toBeUndefined()
    const read = sanitizeSheet(
      { v: 2, levels: [], sub: 'bands', tables: { rows: { ranks: [{ field: 'mtm', dir: 'top', n: 7.4 }, { field: 'mtm', dir: 'top', n: 3 }, { field: 'x', dir: 'up', n: 2 }] } } },
      new Set(),
      () => true,
    )
    expect(tableLayout(read, 'rows').ranks).toEqual([{ field: 'mtm', dir: 'top', n: 7 }])
  })

  it('opens a layout saved with group rows in one table as bands, its levels and tables as they were', () => {
    const rows = { columns: [{ id: 'mtm', width: 90 }], sorting: [{ id: 'mtm', desc: true }] }
    const stored = { v: 2, levels: ['client', 'symbol'], sub: 'tree', tables: { rows } }
    expect(sanitizeSheet(stored, new Set(['client', 'symbol']), () => true)).toEqual({ v: 2, levels: ['client', 'symbol'], sub: 'bands', tables: { rows } })
    // the ways the grid offers stand as stored
    expect(sanitizeSheet({ ...stored, sub: 'boxes' }, new Set(), () => true).sub).toBe('boxes')
    expect(sanitizeSheet({ ...stored, sub: 'bands' }, new Set(), () => true).sub).toBe('bands')
  })

  it('clears every table’s conditions and top / bottom N at once, keeping the rest of each table', () => {
    const cond = { field: 'symbol', op: 'eq' as const, value: 'BSE' }
    let s = setFilter({ ...defaultSheet(), levels: ['symbol'] }, 'level.symbol', (g) => ({ ...g, items: [cond] }))
    s = setFilter(s, 'rows', (g) => ({ ...g, items: [{ field: 'net_qty', op: 'ne' as const, value: 0 }] }))
    s = setRank(setSort(s, 'rows', 'mtm', true), 'rows', 'mtm', { dir: 'top', n: 5 })
    const out = clearFilters(s, ['level.symbol', 'rows'])
    expect(tableLayout(out, 'level.symbol')).toEqual({})
    expect(tableLayout(out, 'rows')).toEqual({ sorting: [{ id: 'mtm', desc: true }] })
  })

  it('names each way of showing the levels in the grid’s words', () => {
    expect(SUB_MODES.map((m) => MODE_WORDS[m])).toEqual(['Bands', 'Sub tables'])
  })
})
