import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import { resolveColumns } from '../core/columns'
import { ChipRow } from './ChipRow'
import { levelTableView, rowsTableView } from './tableView'

type R = { symbol: string; qty: number }
const schema: GridColumn<R>[] = [
  { id: 'symbol', header: 'Underlying', value: (r) => r.symbol },
  { id: 'qty', header: 'Net qty', kind: 'int', value: (r) => r.qty },
]
const level = levelTableView<R>(0, 'level.symbol', resolveColumns(schema as GridColumn<unknown>[], {}), undefined)
const rows = rowsTableView<R>(1, 'rows', resolveColumns(schema, {}), undefined)
const filters = [
  { table: level, filter: { join: 'and' as const, items: [{ field: 'symbol', op: 'eq' as const, value: 'BSE' }] }, ranks: [] },
  { table: rows, filter: { join: 'and' as const, items: [{ field: 'qty', op: 'ne' as const, value: 0 }] }, ranks: [] },
]

describe('the filter chips', () => {
  it('give each filter its own remove button and the whole row one Clear filters', () => {
    const html = renderToStaticMarkup(<ChipRow filters={filters} setBody={() => {}} oneLine={false} />)
    expect(html.match(/aria-label="Remove filter /g)).toHaveLength(2)
    expect(html.match(/>Clear filters</g)).toHaveLength(1)
  })
})
