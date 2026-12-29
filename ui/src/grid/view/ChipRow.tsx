// The filter chips under the toolbar: for every table that filters, its conditions and then its top / bottom N, each
// taken away by its x; one Clear filters at the end takes away every table's. A level's chips name its table, once per
// chip. After a chip goes the keyboard stays in the row (the button now in its place), or goes to the grid when the row
// goes.
import { useRef } from 'react'
import { XIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { StatusBadge } from '@/components/app/badges'
import { removeAt } from '@/lib/filters'
import { cn } from '@/lib/utils'
import { chipLabels } from '../core/chipFilter'
import { clearFilters, ROWS_TABLE, setFilter, setRank, type SheetBody } from '../core/sheet'
import type { GridModel } from '../useGridModel'
import { CHIP, CHIP_GROUP, CHIP_LABEL, CHIP_ROW, CHIP_ROW_WRAP } from './look'
import { CHIPS_LINE } from './phone/look'

/** top / bottom N chips are numbered from here, after any condition's */
const RANK_CHIP = 100_000

export function ChipRow<T>({ filters, setBody, oneLine }: { filters: GridModel<T>['filters']; setBody: (f: (b: SheetBody) => SheetBody) => void; /** on a phone: one line that scrolls sideways, the height is for rows */ oneLine: boolean }) {
  const row = useRef<HTMLDivElement>(null)
  /** Runs `change` (a chip or a table's filters taken away), then puts the focus back where the button `from` was. */
  const leaving = (from: HTMLElement, change: () => void) => {
    const el = row.current
    const at = el ? [...el.querySelectorAll('button')].indexOf(from as HTMLButtonElement) : -1
    // the grid stands beside the row in the grid's card
    const grid = el?.parentElement?.querySelector<HTMLElement>('[role=treegrid]')
    change()
    setTimeout(() => {
      const left = el?.isConnected ? [...el.querySelectorAll<HTMLElement>('button')] : []
      ;(left[Math.min(at, left.length - 1)] ?? grid)?.focus()
    })
  }
  const clearAll = () => setBody((b) => clearFilters(b, filters.map((f) => f.table.key)))
  if (!filters.length) return null
  return (
    <div ref={row} className={cn(CHIP_ROW, oneLine ? CHIPS_LINE : CHIP_ROW_WRAP)}>
      {filters.map(({ table, filter, ranks }) => {
        const prefix = table.key === ROWS_TABLE ? '' : `${table.all[0]?.header ?? ''} table: `
        // filter values are rupees: a chip names the column without the unit its figures are shown in
        const name = (field: string) => table.all.find((c) => c.id === field)?.header ?? field
        const list = chipLabels(filter, ranks, name, prefix, RANK_CHIP)
        const remove = (i: number) => {
          const rank = ranks[i - RANK_CHIP]
          setBody((b) => (rank ? setRank(b, table.key, rank.field, null) : setFilter(b, table.key, (g) => removeAt(g, i))))
        }
        return (
          <div key={table.key} role="group" className={CHIP_GROUP} aria-label={prefix ? `${prefix}filters` : 'Filters'}>
            {list.map((c) => (
              <StatusBadge key={c.index} tone="accent" className={CHIP}>
                <span className={CHIP_LABEL}>{c.label}</span>
                <Button variant="ghost" size="icon-xs" onClick={(e) => leaving(e.currentTarget, () => remove(c.index))} aria-label={`Remove filter ${c.label}`}>
                  <XIcon />
                </Button>
              </StatusBadge>
            ))}
          </div>
        )
      })}
      <Button variant="link" size="xs" onClick={(e) => leaving(e.currentTarget, clearAll)}>
        Clear filters
      </Button>
    </div>
  )
}
