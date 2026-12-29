import { describe, expect, it } from 'vitest'
import { PRODUCT } from '@/lib/brand'
import { defaultSheet, sanitizeSheet, type SheetBody } from './sheet'
import { describeView, readViewFile, viewFile, viewFileName } from './viewFile'

const known = new Set(['client_code', 'symbol', 'mtm', 'margin'])
const sanitize = (raw: unknown) => sanitizeSheet(raw, new Set(['client_code', 'symbol']), (table, id) => table !== 'rows' || known.has(id))
const caption = (id: string) => ({ client_code: 'Client', symbol: 'Underlying', mtm: 'MTM', margin: 'Margin' })[id] ?? id
const now = new Date('2026-12-11T10:00:00Z')

const body: SheetBody = {
  ...defaultSheet(), levels: ['client_code', 'symbol'],
  tables: { rows: { sorting: [{ id: 'mtm', desc: true }], columns: [{ id: 'margin', visible: false }, { id: 'mtm', format: { unit: 'lakhs' } }] } },
}

describe('view files', () => {
  it('writes and reads back views of a grid', () => {
    const file = viewFile('positions.portfolio', [{ name: 'Risk desk', body }], now)
    const read = readViewFile(JSON.stringify(file), 'positions.portfolio', sanitize, (id) => known.has(id), caption)
    expect('views' in read && read.views.map((v) => v.name)).toEqual(['Risk desk'])
    expect('views' in read && read.views[0]?.body).toEqual(body)
    expect('views' in read && read.otherGrid).toBe(false)
  })

  it('names the file after the screen and the view', () => {
    expect(viewFileName('Client portfolio', [{ name: 'Risk desk' }], now)).toBe('Client portfolio Risk desk 20261211-1530.json')
    expect(viewFileName('Client portfolio', [{ name: 'a' }, { name: 'b' }], now)).toBe('Client portfolio layouts 20261211-1530.json')
  })

  it('tells what another grid’s view lost', () => {
    const other = { ...body, levels: ['client_code', 'family'], tables: { rows: { order: ['mtm', 'old_col', 'gone_col'] } } }
    const read = readViewFile(JSON.stringify(viewFile('positions.rows', [{ name: 'X', body: other }], now)), 'positions.portfolio', sanitize, (id) => known.has(id), caption)
    if (!('views' in read)) throw new Error('read failed')
    expect(read.otherGrid).toBe(true)
    expect(read.views[0]?.body.levels).toEqual(['client_code'])
    expect(read.views[0]?.notes).toEqual(['Levels this screen does not have were left out: family.', '2 columns this screen does not have were left out: old_col, gone_col.'])
  })

  it('refuses what is not a views file', () => {
    expect(readViewFile('not json', 'g', sanitize, () => true, caption)).toEqual({ error: 'This file is not a layouts file (it could not be read).' })
    expect(readViewFile('{"kind":"other"}', 'g', sanitize, () => true, caption)).toHaveProperty('error')
    expect(readViewFile(JSON.stringify({ ...viewFile('g', [{ name: 'a', body }]), version: 99 }), 'g', sanitize, () => true, caption)).toEqual({ error: `This file comes from a newer ${PRODUCT}. Update first.` })
  })

  it('describes a view in words', () => {
    expect(describeView(body, caption, () => 31)).toEqual(['Levels Client › Underlying, shown as bands', 'Rows: 31 columns shown, sorted by MTM, largest first, 1 column formatted'])
    expect(describeView({ ...body, sub: 'boxes' }, caption, () => 31)[0]).toBe('Levels Client › Underlying, shown as sub tables')
  })

  it('reads a layout written with group rows in one table as bands, and says so', () => {
    const file = { ...viewFile('positions.portfolio', [], now), views: [{ name: 'EOD', body: { ...body, sub: 'tree' } }] }
    const read = readViewFile(JSON.stringify(file), 'positions.portfolio', sanitize, (id) => known.has(id), caption)
    if (!('views' in read)) throw new Error('read failed')
    expect(read.views[0]?.body).toEqual(body)
    expect(read.views[0]?.notes).toEqual([])
    expect(describeView(read.views[0]!.body, caption, () => 31)[0]).toBe('Levels Client › Underlying, shown as bands')
  })

  // a layout arranged in the Columns dialog names its formula columns in the rows' order and columns
  const fid = 'f_mj3k2l9xab12'
  const withFormula: SheetBody = {
    ...defaultSheet(),
    formulas: [{ id: fid, caption: 'MTM per lot', expr: '[MTM] / 2' }],
    tables: { rows: { order: ['mtm', fid, 'margin'], columns: [{ id: fid, width: 90 }], sorting: [{ id: fid, desc: false }] } },
  }

  it('keeps a layout’s own formula columns without calling them left out', () => {
    const read = readViewFile(JSON.stringify(viewFile('positions.portfolio', [{ name: 'Lots', body: withFormula }], now)), 'positions.portfolio', sanitize, (id) => known.has(id), caption)
    if (!('views' in read)) throw new Error('read failed')
    expect(read.views[0]?.body.formulas?.map((f) => f.id)).toEqual([fid])
    expect(read.views[0]?.body.tables.rows?.order).toEqual(['mtm', fid, 'margin'])
    expect(read.views[0]?.notes).toEqual([])
  })

  it('names and counts a layout’s formula columns in its description', () => {
    // the screen's own columns shown: 30; the formula column is one more, and sorts by its caption, not its id
    expect(describeView(withFormula, caption, () => 30)).toEqual(['No levels: one table of rows', 'Rows: 31 columns shown, sorted by MTM per lot, smallest first', 'Formula columns: MTM per lot'])
    const hidden: SheetBody = { ...withFormula, tables: { rows: { columns: [{ id: fid, visible: false }] } } }
    expect(describeView(hidden, caption, () => 30)[1]).toBe('Rows: 30 columns shown')
  })
})
