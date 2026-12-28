// A column's filter inside a sheet: the same one its funnel opens on the wide grid, without the keyboard coming up for
// its search. Read when the sheet comes to the column and again when the filter changes, not on every live tick.
import { useMemo } from 'react'
import { FilterBody, type ColumnFilter } from '../FilterPopover'

export function ColumnFilterFields({ table, col, filterFor }: { table: number; col: string; filterFor: (table: number, col: string) => ColumnFilter | null }) {
  const filter = useMemo(() => filterFor(table, col), [table, col, filterFor])
  return filter && <FilterBody key={`${table}:${col}`} f={filter} quiet />
}
