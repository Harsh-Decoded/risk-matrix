// What every client gained on each closed day. Enter shows the positions behind a line.
import { useMemo } from 'react'
import { ErrorState } from '@/components/app/states'
import { DataGrid } from '@/grid/DataGrid'
import type { ClientResult, DayResult } from '@/lib/server/types'
import { useNames } from './ClientPick'
import { useDayHistory, type WhichDays, type WhichHeld } from './data'
import { DaysSummary, DaysToolbar } from './Days'
import { BY_CLIENT, resultsSchema } from './schema'
import { useDayActions } from './useDayActions'

const NONE: ClientResult[] = []
const NO_DAYS: DayResult[] = []
const rowKey = (r: ClientResult) => `${r.day} ${r.client} ${r.segment}`
const entityKey = (r: ClientResult) => r.client

type Props = { which: WhichDays; onWhich: (which: WhichDays) => void; onHeld: (which: WhichHeld) => void }

export function ResultsTab({ which, onWhich, onHeld }: Props) {
  const q = useDayHistory(which)
  const names = useNames()
  const { results = NONE, days = NO_DAYS } = q.data ?? {}
  const schema = useMemo(() => resultsSchema(names), [names])
  const { open, rowMenu } = useDayActions(onHeld)
  return (
    <>
      <DaysToolbar which={which} onWhich={onWhich} shown={q.data} />
      <ErrorState error={q.error} what="The results are missing" onRetry={() => void q.refetch()} />
      {!q.error && <DaysSummary days={days} />}
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="day-history.results"
          label="Results"
          title="Results of closed days"
          schema={schema}
          data={q.error ? NONE : results}
          rowKey={rowKey}
          entityKey={entityKey}
          viewKey={JSON.stringify(which)}
          loading={!q.data}
          builtIn={BY_CLIENT}
          onRowClick={open}
          rowMenu={rowMenu}
          empty={q.data?.last === null ? 'No day is closed yet' : 'Nobody had a position on these days'}
        />
      </div>
    </>
  )
}
