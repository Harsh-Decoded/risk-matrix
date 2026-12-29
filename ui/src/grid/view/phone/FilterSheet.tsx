// The filter from the phone's bar, for any column of any table, shown or not: pick the table and the column, then the same
// filter its caption offers (a figure's quick picks and range, the list of values). Conditions in groups open in their
// own window.
import { useMemo, useState } from 'react'
import { ListFilterPlusIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldGroup, FieldTitle } from '@/components/ui/field'
import { ComboField } from '@/components/app/form'
import type { ColumnFilter } from '../FilterPopover'
import type { AnyCol } from '../tableView'
import { ColumnFilterFields } from './ColumnFilterFields'
import { PhoneSheet } from './PhoneSheet'
import { TablePick } from './TablePick'

type Props = {
  tables: readonly { index: number; label: string }[]
  /** every column of a table, in its order */
  columnsOf: (table: number) => readonly AnyCol[]
  filterFor: (table: number, col: string) => ColumnFilter | null
  onConditions: (table: number) => void
}

export function FilterSheet({ open, onClose, ...rest }: Props & { open: boolean; onClose: () => void }) {
  return (
    <PhoneSheet open={open} onClose={onClose} title="Filter">
      <FilterFields {...rest} />
    </PhoneSheet>
  )
}

function FilterFields({ tables, columnsOf, filterFor, onConditions }: Props) {
  const [table, setTable] = useState(tables[0]?.index ?? 0)
  const columns = columnsOf(table)
  // the shown columns first; kept while the table's columns stay, so a live tick does not wipe a search being typed
  const options = useMemo(() => {
    const list = columns.filter((c) => !c.locked && c.source.value)
    return [...list.filter((c) => c.visible), ...list.filter((c) => !c.visible)].map((c) => ({ value: c.id, label: c.caption }))
  }, [columns])
  const [pick, setPick] = useState('')
  const col = options.some((o) => o.value === pick) ? pick : (options[0]?.value ?? '')
  return (
    <FieldGroup>
      <TablePick tables={tables} value={table} onChange={setTable} />
      <Field>
        <FieldTitle>Column</FieldTitle>
        <ComboField required value={col} options={options} onValueChange={setPick} placeholder="Search a column" empty="No column matches" aria-label="Filter by: type to search the columns" />
      </Field>
      {col && <ColumnFilterFields table={table} col={col} filterFor={filterFor} />}
      <Button variant="outline" size="lg" onClick={() => onConditions(table)}>
        <ListFilterPlusIcon data-icon="inline-start" />
        Conditions in groups…
      </Button>
    </FieldGroup>
  )
}
