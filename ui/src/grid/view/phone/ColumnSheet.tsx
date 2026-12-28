// One column on a phone, where a tap on its caption leads: its sort, its filter, what its total shows, its format, and
// whether it shows or groups. A caption stands for every column in its cell (the ones joined into it too), so the sheet
// asks which one.
import { useRef, useState } from 'react'
import { Columns3CogIcon, EyeOffIcon, ListTreeIcon, PaletteIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldGroup, FieldLegend, FieldSet, FieldTitle } from '@/components/ui/field'
import { SelectField, TileField } from '@/components/app/form'
import type { FooterSummary } from '@/grid/core/gridColumn'
import { cellColumns } from '../../core/columns'
import { TOTAL_KINDS, TOTAL_WORDS, totalFits } from '../../core/totals'
import { sortWords } from '../../core/words'
import type { ColumnActions } from '../columnActions'
import { captionAfter } from '../HeaderLane'
import type { ColumnFilter } from '../FilterPopover'
import type { TableView } from '../tableView'
import { ColumnFilterFields } from './ColumnFilterFields'
import { PhoneSheet } from './PhoneSheet'

type Sort = 'asc' | 'desc' | 'none'

export function ColumnSheet<T>({
  open,
  onClose,
  table,
  what,
  col,
  filterFor,
  actions,
  onColumns,
  opener,
}: {
  open: boolean
  onClose: () => void
  table: TableView<T> | undefined
  /** the table in words, when the grid has several: "Client table" */
  what: string
  /** the column whose caption was tapped */
  col: string
  filterFor: (table: number, col: string) => ColumnFilter | null
  actions: ColumnActions
  /** every column of the table */
  onColumns: () => void
  /** the caption the sheet was opened from */
  opener: () => HTMLElement | null
}) {
  const host = table?.cols.find((c) => c.id === col) ?? table?.all.find((c) => c.id === col)
  const inCell = host ? cellColumns(host).filter((c) => !c.locked) : []
  const [pick, setPick] = useState({ of: col, id: '' })
  // where the focus goes as the sheet closes after a change that may take its caption away (none: back to that caption)
  const away = useRef<(() => HTMLElement | null) | null>(null)
  // the one picked, else the one that sorts, else the cell's own column
  const c = (pick.of === col ? inCell.find((x) => x.id === pick.id) : undefined) ?? inCell.find((x) => x.id === table?.sort?.id) ?? inCell[0]
  if (!table || !c) return null
  const { index } = table
  const [asc, desc] = sortWords(c)
  const sort: Sort = table.sort?.id === c.id ? (table.sort.desc ? 'desc' : 'asc') : 'none'
  const level = actions.level(index, c.id)
  /** Does it and closes the sheet: what it changes is seen in the grid, or opens a window of its own. */
  const go = (f: () => void) => () => {
    onClose()
    setTimeout(f)
  }
  /** The same for a change that may take the caption the sheet came from away: the focus goes to the caption found then. */
  const goAway = (f: () => void, target?: string) => () => {
    away.current = captionAfter(opener()?.closest<HTMLElement>('[data-hc]') ?? null, index, col, target)
    go(f)()
  }
  const finalFocus = () => {
    const after = away.current
    away.current = null
    return after?.() ?? true
  }
  return (
    <PhoneSheet open={open} onClose={onClose} title={c.caption} about={[what, c.source.hint].filter(Boolean).join('. ') || undefined} finalFocus={finalFocus}>
      <FieldGroup>
        {inCell.length > 1 && <TileField label="Column" value={c.id} options={inCell.map((x) => ({ value: x.id, label: x.caption }))} onChange={(v) => setPick({ of: col, id: v })} />}
        <TileField<Sort>
          label="Sort"
          value={sort}
          options={[
            { value: 'asc', label: asc },
            { value: 'desc', label: desc },
            { value: 'none', label: 'None' },
          ]}
          onChange={(v) => actions.sort(index, c.id, v === 'none' ? null : v === 'desc')}
        />
        {c.source.value && (
          <FieldSet>
            <FieldLegend variant="label">Filter</FieldLegend>
            <ColumnFilterFields table={index} col={c.id} filterFor={filterFor} />
          </FieldSet>
        )}
        <Field orientation="horizontal" className="justify-between">
          <FieldTitle id="grid-phone-total">Total shows</FieldTitle>
          <SelectField
            value={c.summary}
            options={TOTAL_KINDS.filter((k) => totalFits(c, k)).map((k) => ({ value: k, label: TOTAL_WORDS[k] }))}
            onValueChange={(v) => actions.summary(index, c.id, v as FooterSummary)}
            aria-label={`Total of ${c.caption} shows`}
          />
        </Field>
        <Field orientation="horizontal" className="flex-wrap">
          {/* hiding a column joined into the cell keeps its caption */}
          <Button variant="outline" size="lg" onClick={goAway(() => actions.hide(index, c.id), c.id === col ? undefined : col)}>
            <EyeOffIcon data-icon="inline-start" />
            Hide
          </Button>
          <Button variant="outline" size="lg" onClick={go(() => actions.format(index, c.id))}>
            <PaletteIcon data-icon="inline-start" />
            Format…
          </Button>
          {level && (
            <Button variant="outline" size="lg" onClick={goAway(() => actions.toggleLevel(c.id), col)}>
              <ListTreeIcon data-icon="inline-start" />
              {level === 'add' ? 'Group by this column' : 'Remove this level'}
            </Button>
          )}
          <Button variant="outline" size="lg" onClick={go(onColumns)}>
            <Columns3CogIcon data-icon="inline-start" />
            All columns
          </Button>
        </Field>
      </FieldGroup>
    </PhoneSheet>
  )
}
