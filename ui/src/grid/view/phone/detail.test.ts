import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { BandItem } from '../../core/bands'
import { joinColumns, resolveColumns, shownColumns } from '../../core/columns'
import type { Node } from '../../core/modes'
import { phoneColumns } from '../../core/phoneColumns'
import type { GridModel } from '../../useGridModel'
import { NO_STYLES, rowsTableView, type AnyCol } from '../tableView'
import { detailOf } from './detail'

type R = { client: string; scrip: string; name: string; mtm: number; segment: string; qty: number }
// the client and the contract pinned; the client's name, words and figures after them in the screen's order
const schema: GridColumn<R>[] = [
  { id: 'client', header: 'Client', frozen: true, value: (r) => r.client },
  { id: 'scrip', header: 'Scrip', frozen: true, value: (r) => r.scrip },
  { id: 'name', header: 'Name', value: (r) => r.name },
  { id: 'mtm', header: 'MTM', kind: 'number', value: (r) => r.mtm },
  { id: 'segment', header: 'Segment', value: (r) => r.segment },
  { id: 'qty', header: 'Qty', kind: 'int', value: (r) => r.qty },
]
const all = resolveColumns(schema, {}) as AnyCol[]
const candidates = phoneColumns(joinColumns(shownColumns(all)), () => false)
const table = rowsTableView<R>(0, 'rows', all, undefined, NO_STYLES, { candidates, cols: candidates })
const row = { client: 'C1', scrip: 'NIFTY 24500 CE', name: 'MR. SHAH', mtm: -1234, segment: 'NSEFO', qty: 75 }
const item: BandItem<Node<R>> = { kind: 'row', key: 'C1 NIFTY', table: 0, depth: 0, band: -1, row: { row, i: 0 }, open: false, canOpen: false }
const model = { tables: [table], items: [item], namesOf: () => [], markOfNode: () => undefined, nest: null, L: 0 } as unknown as GridModel<R>

describe('a line’s sheet on a phone', () => {
  it('is titled by the first pinned cell, with the other pinned cells under it', () => {
    const d = detailOf(model, item)
    expect(d?.label).toBe('C1')
    expect(d?.under).toBe('NIFTY 24500 CE')
  })

  it('lists the other columns in the layout’s order, words and figures as the wide screen has them', () => {
    expect(detailOf(model, item)?.lines.map((l) => l.caption)).toEqual(['Name', 'MTM', 'Segment', 'Qty'])
  })
})
