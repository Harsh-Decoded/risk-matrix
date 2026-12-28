// The status bar under the rows: what the grid holds, and the figures of the selected cells (count, sum, average,
// lowest, highest) once a block of figures is selected. On a phone also the line picked, with the way to every column
// of it.
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { numberFormatter, DEFAULT_NUMBER_FORMAT } from '../core/numberFormat'
import type { SelectionStats } from '../core/totals'
import { STATUS, STATUS_FIGURE, STATUS_PHONE } from './look'

const fig = numberFormatter({ ...DEFAULT_NUMBER_FORMAT, decimals: 2 })

export function StatusBar({ rows, note, stats, picked }: { rows: string; note?: string; stats: SelectionStats | null; picked?: { name: string; onDetails: () => void } }) {
  if (picked)
    return (
      <div className={cn(STATUS, STATUS_PHONE)}>
        <span className="min-w-0 truncate">{picked.name}</span>
        <Button variant="outline" size="sm" className="ml-auto shrink-0" aria-haspopup="dialog" onClick={picked.onDetails}>
          Details
        </Button>
      </div>
    )
  return (
    <div className={cn(STATUS)} role="status" aria-live="polite">
      <span>{rows}</span>
      {note && <span>{note}</span>}
      {stats && stats.cells > 1 && (
        <span className="ml-auto flex flex-wrap gap-x-4">
          <span>
            Selected <span className={STATUS_FIGURE}>{stats.cells.toLocaleString('en-IN')}</span> cells
          </span>
          {stats.figures > 0 && (
            <>
              <span>
                Sum <span className={STATUS_FIGURE}>{fig(stats.sum)}</span>
              </span>
              <span>
                Average <span className={STATUS_FIGURE}>{fig(stats.avg)}</span>
              </span>
              <span>
                Lowest <span className={STATUS_FIGURE}>{fig(stats.min)}</span>
              </span>
              <span>
                Highest <span className={STATUS_FIGURE}>{fig(stats.max)}</span>
              </span>
            </>
          )}
        </span>
      )}
    </div>
  )
}
