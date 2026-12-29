import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { FooterSummary } from '@/grid/core/gridColumn'
import { resolveColumns } from '../core/columns'
import { FooterLane } from './FooterLane'
import { rowsTableView } from './tableView'

type R = { client: string; mtm: number }
const schema: GridColumn<R>[] = [
  { id: 'client', header: 'Client', width: 100, value: (r) => r.client },
  { id: 'scrip', header: 'Scrip', width: 100, value: () => 'NIFTY' },
  { id: 'mtm', header: 'MTM', kind: 'number', width: 240, value: (r) => r.mtm },
]
// the top table with its frozen columns unpinned: nothing stays at the left while it scrolls
const table = rowsTableView<R>(0, 'rows', resolveColumns(schema, {}), undefined)
const totals = { id: 'totals', label: 'Total, 2 rows', values: { mtm: 12.5 } }
/** The totals line scrolled sideways so that column `from` is the first one drawn. */
const html = (from: number) => renderToStaticMarkup(<FooterLane line={totals} row={9} table={table} lane={{ indent: 0, stick: 0, from, to: table.cols.length }} height={28} />)

describe('a line under the rows', () => {
  it('is a row of the treegrid, numbered after the list, its figures in cells', () => {
    const at = html(0)
    expect(at).toContain('role="row" aria-rowindex="9"')
    expect(at.match(/role="gridcell"/g)).toHaveLength(3)
  })

  it('keeps its label in the table’s first column, not in whichever column is drawn first', () => {
    expect(html(0)).toContain('>Total, 2 rows<')
    // scrolled past Client: Scrip is drawn first and has no total of its own
    const scrolled = html(1)
    expect(scrolled).not.toContain('>Total, 2 rows<')
    expect(scrolled).toContain('>12.50<')
  })
})

describe('a total’s colour and word', () => {
  // MTM coloured by gain and loss, its total showing the summary picked
  const coloured: GridColumn<R>[] = [schema[0]!, { ...schema[2]!, colour: 'pnl' }]
  const mtmCell = (summary: FooterSummary, mtm: number) => {
    const t = rowsTableView<R>(0, 'rows', resolveColumns(coloured, { columns: [{ id: 'mtm', summary }] }), undefined)
    const out = renderToStaticMarkup(<FooterLane line={{ id: 'totals', label: 'Total, 2 rows', values: { mtm } }} row={9} table={t} lane={{ indent: 0, stick: 0, from: 0, to: t.cols.length }} height={28} />)
    return out.match(/<div[^>]*data-c="mtm"[^>]*>.*?<\/div>/)?.[0] ?? ''
  }

  it('colours a sum as the column colours its figures, with no word before it', () => {
    const cell = mtmCell('sum', -12.5)
    expect(cell).toMatch(/class="[^"]*text-destructive[^"]*"/)
    expect(cell).toContain('>-12.50<')
    expect(cell).not.toContain('<span')
  })

  it('names a count before it, in whole numbers grouped the Indian way and in no colour', () => {
    const cell = mtmCell('count', 123_456)
    expect(cell).toMatch(/<span class="[^"]*text-muted-foreground[^"]*">Count<\/span>1,23,456<\/div>$/)
    expect(cell).not.toMatch(/text-(success|destructive)/)
  })
})
