// The files of the order systems: how far each is read, and every line of them and of the opening file that did not
// become a trade or a position.
import { useState } from 'react'
import { Note } from '@/components/app/text'
import { ErrorState } from '@/components/app/states'
import { ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { fmtDate, fmtInt } from '@/lib/format'
import type { DifferentTrade, LineLeftOut, OpeningLeftOut, OrderSource } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useOrderSystems } from './data'
import { linesLeftOut } from './rules'
import { differentSchema, filesSchema, linesSchema, openingSchema } from './schema'

type View = 'files' | 'lines' | 'different' | 'opening'

const fileKey = (r: OrderSource) => `${r.name}|${r.file}`
const lineKey = (r: LineLeftOut) => `${r.file}|${r.line}`
const differentKey = (r: DifferentTrade) => `${r.other_source}|${r.other_line}`
const openingKey = (r: OpeningLeftOut) => String(r.line)

export function SystemsTab() {
  const [view, setView] = useState<View>('files')
  const q = useOrderSystems()
  const { day = null, sources = [], left_out: lines = [], different = [], opening = [] } = q.data ?? {}
  const total = linesLeftOut(sources)
  const views: [View, string, number][] = [
    ['files', 'Files', sources.length],
    ['lines', 'Lines without a trade', total],
    ['different', 'Reported differently', different.length],
    ['opening', 'Opening file', opening.length],
  ]
  const common = { loading: q.isPending, defaultDensity: 'normal', footer: false } as const
  return (
    <>
      <PageToolbar>
        <ToolbarChoice aria-label="Show" value={[view]} onValueChange={([wanted]) => wanted && setView(wanted as View)}>
          {views.map(([value, label, count]) => (
            <ToolbarChoiceItem key={value} value={value}>
              {label} {fmtInt(count)}
            </ToolbarChoiceItem>
          ))}
        </ToolbarChoice>
        {day && <Note>{fmtDate(day)}</Note>}
      </PageToolbar>
      <ErrorState error={q.error} what="The state of the order systems is missing" onRetry={() => void q.refetch()} />
      {view === 'lines' && total > lines.length && (
        <Note>
          The first {fmtInt(lines.length)} of {fmtInt(total)} lines are listed.
        </Note>
      )}
      <div className="min-h-0 flex-1">
        {view === 'files' && (
          <DataGrid
            {...common}
            gridId="systems.files"
            label="Order systems"
            schema={filesSchema}
            data={sources}
            rowKey={fileKey}
            onRowClick={(r) => r.waiting + r.left_out > 0 && setView('lines')}
            empty="No order system has been read for this day. The page Health says what the reading waits for."
          />
        )}
        {view === 'lines' && (
          <DataGrid
            {...common}
            gridId="systems.lines"
            label="Lines without a trade"
            schema={linesSchema}
            data={lines}
            rowKey={lineKey}
            empty="Every line became a trade"
          />
        )}
        {view === 'different' && (
          <DataGrid
            {...common}
            gridId="systems.different"
            label="Trades reported differently"
            schema={differentSchema}
            data={different}
            rowKey={differentKey}
            empty="No trade is reported in two ways"
          />
        )}
        {view === 'opening' && (
          <DataGrid
            {...common}
            gridId="systems.opening"
            label="Lines of the opening file without a position"
            schema={openingSchema}
            data={opening}
            rowKey={openingKey}
            empty="Every line of the opening file became a position"
          />
        )}
      </div>
    </>
  )
}
