// What was held at the end of a closed day, and what each position brought.
import { useCallback, useMemo } from 'react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { DataGrid } from '@/grid/DataGrid'
import { clientWindow } from '@/lib/clientWindow'
import { missingIn } from '@/lib/dayResults'
import { fmtDate, istToday } from '@/lib/format'
import type { DayResult, HeldAtClose, HeldPosition } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { ClientPick, useNames } from './ClientPick'
import { useHeld, type WhichHeld } from './data'
import { heldSchema } from './schema'

const NONE: HeldPosition[] = []
const rowKey = (r: HeldPosition) => `${r.client} ${r.contract_id}`
const entityKey = (r: HeldPosition) => r.client

export function HeldTab({ which, onWhich }: { which: WhichHeld; onWhich: (which: WhichHeld) => void }) {
  const q = useHeld(which)
  const names = useNames()
  const day = which.day || (q.data?.day ?? '')
  const schema = useMemo(() => heldSchema(names), [names])
  const open = useCallback((r: HeldPosition) => clientWindow.open(r.client), [])
  const result = q.data?.result
  const missing = result && !neverClosed(result) && missingIn(result)
  return (
    <>
      <PageToolbar>
        <Label htmlFor="held-day">Day</Label>
        <Input id="held-day" type="date" className="w-36" value={day} max={istToday()} onChange={(e) => e.target.value && onWhich({ ...which, day: e.target.value })} />
        <ClientPick value={which.client} onPick={(client) => onWhich({ ...which, client })} />
      </PageToolbar>
      <ErrorState error={q.error} what="The positions of the day are missing" onRetry={() => void q.refetch()} />
      {missing && !q.error && (
        <WarningAlert>
          <AlertTitle>{fmtDate(q.data?.day)} is not complete</AlertTitle>
          <AlertDescription>{missing}.</AlertDescription>
        </WarningAlert>
      )}
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="day-history.positions"
          label="Positions"
          title="Positions at the end of a day"
          schema={schema}
          data={q.error ? NONE : (q.data?.positions ?? NONE)}
          rowKey={rowKey}
          entityKey={entityKey}
          viewKey={JSON.stringify(which)}
          loading={!q.data}
          onRowClick={open}
          empty={emptyInWords(q.data)}
        />
      </div>
    </>
  )
}

const neverClosed = (day: DayResult) => day.mtm === null

function emptyInWords(held: HeldAtClose | undefined): string {
  if (held?.day === null) return 'No day is closed yet'
  if (held && held.result === null) return 'Nothing traded on this day'
  return held?.result && neverClosed(held.result) ? 'This day was not closed' : 'Nobody had a position on this day'
}
