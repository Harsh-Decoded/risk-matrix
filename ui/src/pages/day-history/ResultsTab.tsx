// What every client gained on each closed day. Enter shows the positions behind a line.
import { useCallback, useMemo } from 'react'
import { ListIcon, UserIcon, XIcon } from 'lucide-react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { InlineStat } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { clientWindow } from '@/lib/clientWindow'
import { fmtInt, istToday } from '@/lib/format'
import { resultIn } from '@/lib/money'
import type { ClientResult, DayResult } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { ClientPick, useNames } from './ClientPick'
import { useDayHistory, type WhichDays, type WhichHeld } from './data'
import { gapsInWords, totalsOf } from './rules'
import { BY_CLIENT, resultsSchema } from './schema'

const NONE: ClientResult[] = []
const NO_DAYS: DayResult[] = []
const rowKey = (r: ClientResult) => `${r.day} ${r.client} ${r.segment}`
const entityKey = (r: ClientResult) => r.client

type Props = { which: WhichDays; onWhich: (which: WhichDays) => void; onHeld: (which: WhichHeld) => void }

export const ALL: WhichDays = { first: '', last: '', client: '' }

export function ResultsTab({ which, onWhich, onHeld }: Props) {
  const q = useDayHistory(which)
  const names = useNames()
  const { results = NONE, days = NO_DAYS } = q.data ?? {}
  const first = which.first || (q.data?.first ?? '')
  const last = which.last || (q.data?.last ?? '')
  const schema = useMemo(() => resultsSchema(names), [names])
  const totals = useMemo(() => totalsOf(days), [days])
  const gaps = useMemo(() => gapsInWords(days), [days])
  const open = useCallback((r: ClientResult) => onHeld({ day: r.day, client: r.client }), [onHeld])
  const rowMenu = useCallback(
    (r: ClientResult): RowAction[] => [
      { label: 'Positions at the end of the day', icon: ListIcon, onSelect: () => open(r) },
      { label: 'Open the client', icon: UserIcon, onSelect: () => clientWindow.open(r.client) },
    ],
    [open],
  )
  const isPicked = Object.values(which).some(Boolean)
  // an emptied date is one that is still being typed
  const setDay = (end: 'first' | 'last') => (day: string) => day && onWhich({ ...which, first, last, [end]: day })
  return (
    <>
      <PageToolbar>
        <Label htmlFor="history-first">From</Label>
        <Input id="history-first" type="date" className="w-36" value={first} max={last || istToday()} onChange={(e) => setDay('first')(e.target.value)} />
        <Label htmlFor="history-last">Until</Label>
        <Input id="history-last" type="date" className="w-36" value={last} min={first || undefined} max={istToday()} onChange={(e) => setDay('last')(e.target.value)} />
        <ClientPick value={which.client} onPick={(client) => onWhich({ ...which, client })} />
        {isPicked && (
          <Button variant="ghost" size="sm" onClick={() => onWhich(ALL)}>
            <XIcon data-icon="inline-start" />
            Clear
          </Button>
        )}
      </PageToolbar>
      <ErrorState error={q.error} what="The results are missing" onRetry={() => void q.refetch()} />
      {q.data && !q.error && totals.closed > 0 && (
        <div className="flex flex-wrap gap-x-4 gap-y-1">
          <InlineStat label="Closed days">{fmtInt(totals.closed)}</InlineStat>
          <InlineStat label="MTM of these days">₹ {resultIn('rupee', totals.mtm)}</InlineStat>
        </div>
      )}
      {gaps !== null && !q.error && (
        <WarningAlert>
          <AlertTitle>Not every day is complete</AlertTitle>
          <AlertDescription>{gaps}</AlertDescription>
        </WarningAlert>
      )}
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
