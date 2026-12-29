// A line under the rows, stuck at the bottom of the scroller: the grid's totals, then the page's own lines, each figure
// under its column of the top table.
import type { Value } from '@/grid/core/expr'
import { cn } from '@/lib/utils'
import { totalsText } from '../core/totals'
import { cellPlace, laneColumns, laneTemplate, type LaneGeom } from './lane'
import { FIGURE, FOOT_CELL, PINNED, PIN_EDGE, TOTALS_WORD } from './look'
import { WRAPPED } from './phone/look'
import type { TableView } from './tableView'

export type FootLine = { id: string; label: string; values: Record<string, Value> }

export function FooterLane<T>({
  line,
  row,
  table,
  lane,
  height,
  phone,
}: {
  line: FootLine
  /** its row number in the treegrid (aria-rowindex) */
  row: number
  table: TableView<T>
  lane: LaneGeom
  height: number
  /** the label on two lines, no hint of a right-click */
  phone?: boolean
}) {
  const cols = laneColumns(table, lane.from, lane.to)
  const lastPinned = table.spans.pinned - 1
  const hint = line.id === 'totals' && !phone ? 'Right-click: what the total shows' : undefined
  return (
    <div
      role="row"
      aria-rowindex={row}
      data-t={table.index}
      data-b=""
      data-foot={line.id === 'totals' ? table.index : undefined}
      className="grid"
      style={{ position: 'sticky', left: lane.stick, marginLeft: lane.indent, width: table.spans.width, height, gridTemplateColumns: laneTemplate(table, lane.from, lane.to) }}
    >
      {cols.map(([c, i], n) => {
        const v = line.values[c.id] ?? null
        const shown = totalsText(c.summary, v, (x) => table.text({ i: 0 }, c, x))
        // the label goes in the table's first column (not whichever is drawn first), never over a figure
        const labelled = i === 0 && (v === null || !c.figure)
        return (
          <div
            key={c.id}
            role="gridcell"
            aria-colindex={i + 1}
            data-c={c.id}
            className={cn(FOOT_CELL, c.figure && FIGURE, c.summary !== 'count' && table.tone(c, v), i < table.spans.pinned && PINNED, i === lastPinned && PIN_EDGE)}
            style={cellPlace(table, lane, i, n)}
            title={i === 0 ? line.label : hint}
          >
            {labelled ? (
              phone ? (
                <span className={WRAPPED}>{line.label}</span>
              ) : (
                line.label
              )
            ) : (
              <>
                {shown.word && <span className={TOTALS_WORD}>{shown.word}</span>}
                {shown.text}
              </>
            )}
          </div>
        )
      })}
    </div>
  )
}
