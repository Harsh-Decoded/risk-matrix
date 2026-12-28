import type { ComponentProps, MemoExoticComponent, ReactElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { BandItem } from '../core/bands'
import { joinColumns, resolveColumns, shownColumns } from '../core/columns'
import type { Node } from '../core/modes'
import { phoneColumns } from '../core/phoneColumns'
import type { ColumnActions } from './columnActions'
import { HeaderLane } from './HeaderLane'
import { Line } from './Line'
import { NO_STYLES, rowsTableView } from './tableView'

type R = { client: string; scrip: string; mtm: number; lots: number }
const rows: R[] = [
  { client: 'C1', scrip: 'NIFTY', mtm: 10, lots: 2 },
  { client: 'C1', scrip: 'BANKNIFTY', mtm: 2.5, lots: 1 },
]
const schema: GridColumn<R>[] = [
  { id: 'client', header: 'Client', width: 100, value: (r) => r.client },
  { id: 'scrip', header: 'Scrip', width: 100, value: (r) => r.scrip },
  { id: 'mtm', header: 'MTM', kind: 'number', width: 240, value: (r) => r.mtm },
  { id: 'lots', header: 'Lots', kind: 'int', width: 100, value: (r) => r.lots },
]
// a sub-table whose frozen columns the user unpinned: nothing stays at the left while it scrolls
const table = rowsTableView<R>(1, 'rows', resolveColumns(schema, {}), undefined)
// the same columns with MTM first
const mtmFirst = rowsTableView<R>(1, 'rows', resolveColumns([schema[2]!, schema[0]!], {}), undefined)
const actions = new Proxy({}, { get: () => () => undefined }) as ColumnActions

type LineProps = ComponentProps<typeof Line<R>>
const band = { table: 1, depth: 1, band: 0 }
const head: BandItem<Node<R>> = { kind: 'head', key: 'C1\u0002head', ...band }
const title: BandItem<Node<R>> = { kind: 'title', key: 'C1\u0002title', ...band, owner: 0, end: 5, text: 'Positions of C1' }
const row: BandItem<Node<R>> = { kind: 'row', key: 'C1\u0002NIFTY', ...band, row: { row: rows[0]!, i: 0 }, open: false, canOpen: true }
const foot: BandItem<Node<R>> = { kind: 'foot', key: 'C1\u0002foot', ...band, rows: rows.map((r, i) => ({ row: r, i })) }

/** A line of the sub-table, scrolled sideways so that column `from` is the first one drawn. */
const props = (item: BandItem<Node<R>>, from: number, more: Partial<LineProps> = {}): LineProps => ({
  item,
  band: '0',
  index: 3,
  top: 0,
  height: 28,
  ownH: 28,
  width: 800,
  viewW: 800,
  table,
  ranges: undefined,
  lane: { indent: 20, stick: 20, from, to: (more.table ?? table).cols.length },
  step: 20,
  boxed: false,
  selected: false,
  mark: undefined,
  values: undefined,
  flash: () => undefined,
  flashSig: '',
  onToggle: () => undefined,
  actions,
  ...more,
})
const html = (p: LineProps) => renderToStaticMarkup(<Line {...p} />)

describe('a line scrolled sideways with nothing pinned', () => {
  it('shows a total where the totals words used to land, the words staying in the table’s first column', () => {
    const values = { mtm: 12.5, lots: 3 }
    const scrolled = html(props(foot, 2, { values }))
    expect(scrolled).not.toContain('Total, 2 rows')
    expect(scrolled).toContain('>12.50<')
    expect(html(props(foot, 0, { values }))).toContain('>Total, 2 rows<')
  })

  it('never puts the totals words over a total in the first column', () => {
    expect(html(props(foot, 0, { table: mtmFirst, values: { mtm: 5 } }))).not.toContain('Total, 2 rows')
    expect(html(props(foot, 0, { table: mtmFirst, values: {} }))).toContain('>Total, 2 rows<')
  })

  it('draws the triangle and the row’s mark in the table’s first column only', () => {
    const mark = { kind: 'short', tone: 'breach' as const, reason: 'Shortfall of 5' }
    const scrolled = html(props(row, 2, { mark }))
    expect(scrolled).not.toContain('aria-label="Open"')
    expect(scrolled).not.toContain('Shortfall of 5')
    // the MTM cell reads as any other cell: its figure, with the whole text on hover
    expect(scrolled).toContain('title="10.00"')
    const atStart = html(props(row, 0, { mark }))
    expect(atStart).toContain('aria-label="Open"')
    expect(atStart).toContain('Shortfall of 5')
  })
})

describe('a sub-table’s header line', () => {
  it('hands Down (back to the rows) and the captions’ reveal to its header, as the grid’s own header has them', () => {
    const onHeadLeave = () => undefined
    const onHeadReveal = () => undefined
    const inner = (Line as unknown as MemoExoticComponent<(p: LineProps) => ReactElement<{ children: ReactElement[] }>>).type
    const lane = inner(props(head, 0, { onHeadLeave, onHeadReveal })).props.children.find((c) => c?.type === HeaderLane) as ReactElement<ComponentProps<typeof HeaderLane>>
    expect(lane.props.onLeave).toBe(onHeadLeave)
    expect(lane.props.onReveal).toBe(onHeadReveal)
  })
})

describe('the treegrid’s rows', () => {
  it('numbers a line after the grid’s own header and gives a title line one cell across its table', () => {
    const t = html(props(title, 0))
    // line 3 of the list: the header is row 1
    expect(t).toContain('role="row" aria-rowindex="5"')
    expect(t).toContain('role="gridcell" aria-colspan="4"')
    expect(html(props(row, 0))).toContain('aria-rowindex="5"')
  })
})

describe('a line on a phone', () => {
  // the client and the contract both pinned by the layout
  const all = resolveColumns(schema, { columns: [{ id: 'client', pinned: true }, { id: 'scrip', pinned: true }] })
  const candidates = phoneColumns(joinColumns(shownColumns(all)), () => false)
  const onPhone = rowsTableView<R>(1, 'rows', all, undefined, NO_STYLES, { candidates, cols: candidates })
  const phone = { namesOf: () => [], onDetails: () => undefined }

  it('names the line by its first pinned column alone, the second pinned beside it in a cell of its own', () => {
    const out = html(props(row, 2, { table: onPhone, phone }))
    expect(out).toContain('aria-label="C1, open"')
    // the contract stays at the left after the client's cell (20 px of indent, then the client's 100)
    expect(out).toMatch(/data-c="scrip" class="[^"]*sticky[^"]*" style="left:120px"/)
    expect(out).toMatch(/data-c="scrip"[^>]*><span[^>]*>NIFTY<\/span><\/div>/)
  })

  it('gives each pinned column a caption of its own, both stuck at the left', () => {
    const out = html(props(head, 2, { table: onPhone, phone }))
    expect(out).toContain('aria-label="Client: sort, filter and more"')
    expect(out).toMatch(/data-hc="1:scrip" class="[^"]*sticky[^"]*" style="left:120px"/)
  })
})

describe('a marked row', () => {
  const mark = { kind: 'short', tone: 'breach' as const, reason: 'Shortfall of 5' }

  it('draws its "!" bold in the mark’s colour before the name, on the wide grid and on a phone', () => {
    expect(html(props(row, 0, { mark }))).toMatch(/<span class="shrink-0 font-bold text-destructive" title="Shortfall of 5">!/)
    const all = resolveColumns(schema, {})
    const candidates = phoneColumns(joinColumns(shownColumns(all)), () => false)
    const onPhone = rowsTableView<R>(1, 'rows', all, undefined, NO_STYLES, { candidates, cols: candidates })
    const out = html(props(row, 0, { table: onPhone, phone: { namesOf: () => [], onDetails: () => undefined }, mark }))
    expect(out).toMatch(/<span class="shrink-0 font-bold text-destructive">!<span class="sr-only">Shortfall of 5<\/span>/)
  })
})
