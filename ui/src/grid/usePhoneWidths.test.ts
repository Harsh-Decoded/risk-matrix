import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { LevelRow } from '@/grid/core/levels'
import type { BandItem } from './core/bands'
import { joinColumns, resolveColumns, shownColumns } from './core/columns'
import { laneScroll, revealInLane } from './core/columnSpans'
import type { Node } from './core/modes'
import { phoneColumns } from './core/phoneColumns'
import { atWidths, type PhoneMeasure } from './core/phoneWidths'
import { ROWS_TABLE, levelTable } from './core/sheet'
import { aggregate } from './core/totals'
import { NO_WIDTHS, PhoneRuler, type PhoneWidths } from './usePhoneWidths'
import { levelTableView, NO_STYLES, rowsTableView, type AnyCol, type TableView } from './view/tableView'

// every letter, digit and caption letter is 10 px
const by: PhoneMeasure = { cell: (t) => t.length * 10, total: (t) => t.length * 10, head: (t) => t.length * 10 }
const ROOM = 14
/** a caption of a column that filters keeps room for its funnel and the edge that drags its width */
const cap = (caption: string) => caption.length * 10 + ROOM + 24
const TEXT = 12

type R = { scrip: string; mtm: number | null; margin: number | null }
const figure = <X,>(id: string, value: (r: X) => number | null): GridColumn<X> => ({ id, header: id, kind: 'number', decimals: 0, value })
const schema: GridColumn<R>[] = [{ id: 'scrip', header: 'Scrip', frozen: true, value: (r) => r.scrip }, figure('mtm', (r: R) => r.mtm), figure('margin', (r: R) => r.margin)]
const G = { scrip: 'NIFTY', mtm: 5, margin: null }

const arranged = (all: readonly AnyCol[]) => phoneColumns(joinColumns(shownColumns(all)), () => false) as AnyCol[]
function rowsTable(index = 0) {
  const all = resolveColumns(schema, {}) as AnyCol[]
  const candidates = arranged(all)
  return rowsTableView<R>(index, ROWS_TABLE, all, undefined, NO_STYLES, { candidates, cols: atWidths(candidates, undefined) })
}
const rowItem = (row: R, i: number): BandItem<Node<R>> => ({ kind: 'row', key: row.scrip, table: 0, depth: 0, band: -1, row: { row, i }, open: false, canOpen: false })
const model = <X,>(tables: TableView<X>[], items: BandItem<Node<X>>[], more: Partial<Parameters<PhoneRuler<X>['widths']>[1]> = {}) => ({
  tables,
  items,
  totals: [],
  footOf: () => undefined,
  headTable: 0,
  namesOf: (g: LevelRow<X>) => [g.value],
  markOfNode: () => undefined,
  filters: [],
  ...more,
})
const px = (w: PhoneWidths, key = ROWS_TABLE) => Object.fromEntries(w.get(key)?.widths ?? [])

describe('a table’s widths on a phone', () => {
  it('come from what its lines show, and leave out a column that shows nothing', () => {
    const t = [rowsTable()]
    const w = new PhoneRuler<R>().widths(NO_WIDTHS, model(t, [{ ...G, mtm: 5 }, { ...G, scrip: 'BANKNIFTY', mtm: -1234 }].map(rowItem)), by, TEXT)
    expect(px(w)).toEqual({ scrip: 'BANKNIFTY'.length * 10 + ROOM, mtm: '-1,234'.length * 10 + ROOM })
  })

  it('grow with a row that changed, never shrink, and stay the same map while nothing grows', () => {
    const t = [rowsTable()]
    const ruler = new PhoneRuler<R>()
    const first = ruler.widths(NO_WIDTHS, model(t, [rowItem({ ...G, mtm: 1000 }, 0)]), by, TEXT)
    const smaller = ruler.widths(first, model(t, [rowItem({ ...G, mtm: 7 }, 0)]), by, TEXT)
    expect(smaller).toBe(first)
    const larger = ruler.widths(first, model(t, [rowItem({ ...G, mtm: 123456, margin: 12 }, 0)]), by, TEXT)
    // and a column comes in with its first figure
    expect(px(larger)).toEqual({ ...px(first), mtm: '1,23,456'.length * 10 + ROOM, margin: cap('margin') })
  })

  it('hold the totals, and start anew with other columns', () => {
    const items = [rowItem(G, 0)]
    const ruler = new PhoneRuler<R>()
    const w = ruler.widths(NO_WIDTHS, model([rowsTable()], items, { totals: [{ id: 'totals', label: 'Total', values: { mtm: 1234567 } }] }), by, TEXT)
    expect(px(w).mtm).toBe('12,34,567'.length * 10 + ROOM)
    expect(px(ruler.widths(w, model([rowsTable()], items), by, TEXT)).mtm).toBe(cap('mtm'))
  })
})

describe('two pinned columns on a phone', () => {
  type P = { client: string; scrip: string; mtm: number; qty: number; margin: number }
  const schemaP: GridColumn<P>[] = [
    { id: 'client', header: 'Client', frozen: true, value: (r) => r.client },
    { id: 'scrip', header: 'Scrip', frozen: true, value: (r) => r.scrip },
    figure('mtm', (r: P) => r.mtm),
    figure('qty', (r: P) => r.qty),
    figure('margin', (r: P) => r.margin),
  ]
  const all = resolveColumns(schemaP, {}) as AnyCol[]
  const candidates = arranged(all)
  const table = (w: PhoneWidths) => rowsTableView<P>(0, ROWS_TABLE, all, undefined, NO_STYLES, { candidates, cols: atWidths(candidates, w.get(ROWS_TABLE)) })
  const row = { client: 'C130', scrip: 'NIFTY 24500 CE', mtm: -1234, qty: 75, margin: 123456 }
  const line: BandItem<Node<P>> = { kind: 'row', key: 'C130 NIFTY', table: 0, depth: 0, band: -1, row: { row, i: 0 }, open: false, canOpen: false }
  /** The widths pass after pass, the table drawn at those found so far, as the grid does. */
  function settled(): PhoneWidths {
    const ruler = new PhoneRuler<P>()
    let w = NO_WIDTHS
    for (let pass = 0; pass < 5; pass++) {
      const next = ruler.widths(w, model([table(w)], [line]), by, TEXT)
      if (next === w) break
      w = next
    }
    return w
  }

  it('give each its own width: the first by the name it holds, the second by its own words', () => {
    // the code alone, with no contract under it to make room for; the contract in its own cell, on two lines
    expect(px(settled())).toEqual({ client: cap('client'), scrip: '24500 CE'.length * 10 + ROOM, mtm: '-1,234'.length * 10 + ROOM, qty: cap('qty'), margin: cap('margin') })
  })

  it('keep both at the left and bring every other column whole into view beside them', () => {
    const t = table(settled())
    expect(t.cols.map((c) => `${c.id}${c.pinned ? ' pinned' : ''}`)).toEqual(['client pinned', 'scrip pinned', 'mtm', 'qty', 'margin'])
    expect(t.spans.pinned).toBe(2)
    expect(t.spans.pinnedWidth).toBe(t.cols[0]!.width + t.cols[1]!.width)
    // a 320 px phone, the table wider than the screen: each column scrolled to, from either end
    const view = 320
    expect(t.spans.width).toBeGreaterThan(view)
    for (const from of [0, t.spans.width]) {
      for (let col = t.spans.pinned; col < t.spans.count; col++) {
        const at = laneScroll(t.spans, 0, view, revealInLane(t.spans, col, from, 0, view))
        expect(t.spans.lefts[col]! - at).toBeGreaterThanOrEqual(t.spans.pinnedWidth)
        expect(t.spans.lefts[col + 1]! - at).toBeLessThanOrEqual(view)
      }
    }
  })
})

describe('the levels’ tables on a phone', () => {
  it('give a column one width, and the name less by what its table stands in', () => {
    const level = (i: number, name: string): TableView<R> => {
      const cols: GridColumn<LevelRow<R>>[] = [{ id: 'key', header: name, frozen: true, value: (g) => g.value }, figure('mtm', (g: LevelRow<R>) => g.sums.mtm ?? null)]
      const all = resolveColumns(cols, {}) as AnyCol[]
      const candidates = arranged(all)
      return levelTableView<R>(i, levelTable(name), all, undefined, NO_STYLES, { candidates, cols: atWidths(candidates, undefined) })
    }
    const group = (value: string, depth: number, mtm: number): LevelRow<R> => ({ key: value, value, path: Array.from({ length: depth + 1 }, () => value), count: 2, rows: [], marks: {}, sums: { mtm } }) as unknown as LevelRow<R>
    const item = (g: LevelRow<R>, table: number): BandItem<Node<R>> => ({ kind: 'row', key: g.value, table, depth: table, band: -1, row: { level: g, i: 0 }, open: false, canOpen: false })
    const tables = [level(0, 'Family'), level(1, 'Client'), rowsTable(2)]
    const w = new PhoneRuler<R>().widths(NO_WIDTHS, model(tables, [item(group('Family-DE', 0, 5), 0), item(group('C1', 1, 123456), 1)]), by, TEXT)
    const family = px(w, levelTable('Family'))
    const client = px(w, levelTable('Client'))
    expect(family.mtm).toBe('1,23,456'.length * 10 + ROOM)
    expect(client.mtm).toBe(family.mtm)
    // 8 px of step and the rule at the sub-table's left edge
    expect(family.key! - client.key!).toBe(9)
    // the rows' table has no line yet: no widths
    expect(w.has(ROWS_TABLE)).toBe(false)
  })
})

describe('a sub-table’s totals on a phone', () => {
  type P = { scrip: string; mtm: number; side: string }
  const schemaP: GridColumn<P>[] = [{ id: 'scrip', header: 'Scrip', frozen: true, value: (r) => r.scrip }, figure('mtm', (r: P) => r.mtm), { id: 'side', header: 'Side', value: (r) => r.side }]

  it('are read again once the table draws their columns, so a total that is not the sum is never cut', () => {
    // MTM totals its least figure, Side counts its lines: the group's sum (1) is not what the totals line draws
    const all = resolveColumns(schemaP, { columns: [{ id: 'mtm', summary: 'min' }, { id: 'side', summary: 'count' }] }) as AnyCol[]
    const candidates = arranged(all)
    const clientAll = resolveColumns<LevelRow<P>>([{ id: 'key', header: 'Client', frozen: true, value: (g) => g.value }], {}) as AnyCol[]
    const clientCandidates = arranged(clientAll)
    const rows: P[] = [
      { scrip: 'A', mtm: 1000, side: 'Buy' },
      { scrip: 'B', mtm: -999, side: 'Sell' },
    ]
    const g = { key: 'C1', value: 'C1', path: ['C1'], count: 2, rows, marks: {}, sums: { mtm: 1 } } as unknown as LevelRow<P>
    const lines = rows.map((row, i): Node<P> => ({ row, i }))
    const items: BandItem<Node<P>>[] = [
      { kind: 'row', key: 'C1', table: 0, depth: 0, band: -1, row: { level: g, i: 0 }, open: true, canOpen: true },
      { kind: 'title', key: 'C1 title', table: 1, depth: 1, band: 1, owner: 0, end: 5, text: 'Positions of C1' },
      { kind: 'head', key: 'C1 head', table: 1, depth: 1, band: 1 },
      ...lines.map((row): BandItem<Node<P>> => ({ kind: 'row', key: `C1 ${row.row!.scrip}`, table: 1, depth: 1, band: 1, row, open: false, canOpen: false })),
      { kind: 'foot', key: 'C1 foot', table: 1, depth: 1, band: 1, rows: lines },
    ]
    // pass after pass as the grid draws: the tables at the widths found so far, the band read first while its table has none
    const ruler = new PhoneRuler<P>()
    let w = NO_WIDTHS
    for (let pass = 0; pass < 10; pass++) {
      const tables = [
        levelTableView<P>(0, levelTable('client'), clientAll, undefined, NO_STYLES, { candidates: clientCandidates, cols: atWidths(clientCandidates, w.get(levelTable('client'))) }),
        rowsTableView<P>(1, ROWS_TABLE, all, undefined, NO_STYLES, { candidates, cols: atWidths(candidates, w.get(ROWS_TABLE)) }),
      ]
      // the band's totals as the grid works them out: the group's sums, any other summary over its lines for the columns
      // the table draws
      const footOf = () => {
        const t = tables[1]!
        const out = t.foot(g)
        for (const c of t.cols) {
          if (c.summary === 'sum') continue
          if (c.summary === 'none') delete out[c.id]
          else out[c.id] = aggregate(lines.map((n) => t.value(n, c)), c.summary)
        }
        return out
      }
      const next = ruler.widths(w, model(tables, items, { footOf }), by, TEXT)
      if (next === w) break
      w = next
    }
    // the word, its space and the figure
    expect(px(w)).toMatchObject({ mtm: 'Min -999'.length * 10 + ROOM, side: 'Count 2'.length * 10 + ROOM })
  })
})

describe('a cell with columns joined into it, on a phone', () => {
  type J = { scrip: string; qty: number; lots: number; seg: string | null; pan: string | null }
  const schemaJ: GridColumn<J>[] = [
    { id: 'scrip', header: 'Scrip', frozen: true, value: (r) => r.scrip },
    figure('qty', (r: J) => r.qty),
    figure('lots', (r: J) => r.lots),
    { id: 'seg', header: 'Seg', value: (r) => r.seg },
    { id: 'pan', header: 'PAN', value: (r) => r.pan },
  ]
  // linked in the Columns dialog: Lots drawn in the Qty cell, PAN in the Seg cell
  const joined = () => {
    const all = resolveColumns(schemaJ, { columns: [{ id: 'lots', join: true }, { id: 'pan', join: true }] }) as AnyCol[]
    const candidates = arranged(all)
    return rowsTableView<J>(0, ROWS_TABLE, all, undefined, NO_STYLES, { candidates, cols: atWidths(candidates, undefined) })
  }
  const line = (row: J): BandItem<Node<J>> => ({ kind: 'row', key: row.scrip, table: 0, depth: 0, band: -1, row: { row, i: 0 }, open: false, canOpen: false })

  it('give a figure room for its own figure, then each joined one after the gap', () => {
    const w = new PhoneRuler<J>().widths(NO_WIDTHS, model([joined()], [line({ scrip: 'NIFTY', qty: 1500, lots: 20, seg: 'FO', pan: 'ABCDE1234F' })]), by, TEXT)
    expect(px(w).qty).toBe('1,500'.length * 10 + 8 + '20'.length * 10 + ROOM)
  })

  it('keep a cell whose own value is empty while a column joined into it has text', () => {
    const w = new PhoneRuler<J>().widths(NO_WIDTHS, model([joined()], [line({ scrip: 'NIFTY', qty: 1500, lots: 20, seg: null, pan: 'ABCDE1234F' })]), by, TEXT)
    // the empty Seg's dash on the first line, the PAN on the second
    expect(px(w).seg).toBe('ABCDE1234F'.length * 10 + ROOM)
  })
})

describe('what a phone keeps of the texts a column shows', () => {
  it('is one per digit pattern of a figure, however many prices tick by', () => {
    type L = { scrip: string; price: number }
    const schemaL: GridColumn<L>[] = [{ id: 'scrip', header: 'Scrip', frozen: true, value: (r) => r.scrip }, { ...figure('price', (r: L) => r.price), decimals: 2, rowDecimals: () => 2 }]
    const all = resolveColumns(schemaL, {}) as AnyCol[]
    const candidates = arranged(all)
    const t = [rowsTableView<L>(0, ROWS_TABLE, all, undefined, NO_STYLES, { candidates, cols: atWidths(candidates, undefined) })]
    let prices = 0
    const counting: PhoneMeasure = { ...by, cell: (s, f) => ((prices += f ? 1 : 0), by.cell(s, f)) }
    const ruler = new PhoneRuler<L>()
    let w = NO_WIDTHS
    // each tick a new row with a new price: 100.00, 100.01 … 104.99
    for (let i = 0; i < 500; i++) {
      const row = { scrip: 'NIFTY', price: 100 + i / 100 }
      w = ruler.widths(w, model(t, [{ kind: 'row', key: row.scrip, table: 0, depth: 0, band: -1, row: { row, i: 0 }, open: false, canOpen: false }]), counting, TEXT)
    }
    expect(prices).toBe(1)
  })

  it('and one per digit pattern of a figure’s total', () => {
    const all = resolveColumns(schema, { columns: [{ id: 'mtm', summary: 'min' }] }) as AnyCol[]
    const candidates = arranged(all)
    const t = [rowsTableView<R>(0, ROWS_TABLE, all, undefined, NO_STYLES, { candidates, cols: atWidths(candidates, undefined) })]
    let totals = 0
    const counting: PhoneMeasure = { ...by, total: (s, f) => ((totals += 1), by.total(s, f)) }
    const ruler = new PhoneRuler<R>()
    let w = NO_WIDTHS
    const items = [rowItem(G, 0)]
    // the grid's totals line is worked out on every pass: its least figure moves with the market
    for (let i = 0; i < 500; i++) w = ruler.widths(w, model(t, items, { totals: [{ id: 'totals', label: 'Total', values: { mtm: 1000 + i } }] }), counting, TEXT)
    expect(totals).toBe(1)
  })
})
