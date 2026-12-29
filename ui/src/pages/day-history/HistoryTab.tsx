// What every client gained and needed on each day, over all segments. Enter shows the positions behind a line.
import { useMemo, useState } from 'react'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { fmtDate } from '@/lib/format'
import type { DayResult, HistoryLine } from '@/lib/server/types'
import { useNames } from './ClientPick'
import { useClientHistory, type WhichDays, type WhichHeld } from './data'
import { DaysSummary, DaysToolbar } from './Days'
import { isShort } from './rules'
import { BY_CLIENT, historySchema } from './schema'
import { useDayActions } from './useDayActions'

const NONE: HistoryLine[] = []
const NO_DAYS: DayResult[] = []
const rowKey = (r: HistoryLine) => `${r.day} ${r.client}`
const entityKey = (r: HistoryLine) => r.client

type Props = { which: WhichDays; onWhich: (which: WhichDays) => void; onHeld: (which: WhichHeld) => void }

export function HistoryTab({ which, onWhich, onHeld }: Props) {
  const [shortOnly, setShortOnly] = useState(false)
  const q = useClientHistory(which)
  const names = useNames()
  const { lines = NONE, days = NO_DAYS, since = null } = q.data ?? {}
  const schema = useMemo(() => historySchema(names, days), [names, days])
  const rows = useMemo(() => (shortOnly ? lines.filter(isShort) : lines), [lines, shortOnly])
  const { open, rowMenu } = useDayActions(onHeld)
  return (
    <>
      <DaysToolbar which={which} onWhich={onWhich} shown={q.data}>
        <ToolbarToggle pressed={shortOnly} onPressedChange={setShortOnly}>
          Only not covered
        </ToolbarToggle>
      </DaysToolbar>
      <ErrorState error={q.error} what="The history is missing" onRetry={() => void q.refetch()} />
      {!q.error && <DaysSummary days={days} />}
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="day-history.clients"
          label="Days"
          title="History of clients"
          schema={schema}
          data={q.error ? NONE : rows}
          rowKey={rowKey}
          entityKey={entityKey}
          viewKey={`${JSON.stringify(which)} ${shortOnly}`}
          loading={!q.data}
          builtIn={BY_CLIENT}
          onRowClick={open}
          rowMenu={rowMenu}
          empty={q.data?.last === null ? 'No day is closed yet' : shortOnly && lines.length > 0 ? 'No day is known to be short of funds' : 'Nobody had a position on these days'}
        />
      </div>
      {since !== null && <Note>The first day that was closed is {fmtDate(since)}. The sums of the month and of the financial year have nothing from before it.</Note>}
    </>
  )
}
