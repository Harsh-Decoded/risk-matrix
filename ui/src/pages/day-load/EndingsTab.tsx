// What became of the positions whose contract ended on a day: money, shares, a future, or nothing.
import { useMemo, useState } from 'react'
import { SelectField } from '@/components/app/form'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { Note } from '@/components/app/text'
import { ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { fmtDate } from '@/lib/format'
import type { EndingLine } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useEndings } from './data'
import { notClosedInWords } from './rules'
import { endingsSchema } from './schema'

const NONE: EndingLine[] = []
const rowKey = (r: EndingLine) => `${r.client} ${r.contract_id}`

export function EndingsTab() {
  const [picked, setPicked] = useState('')
  const [deliveredOnly, setDeliveredOnly] = useState(false)
  const q = useEndings(picked)
  const { days = [], day = null, not_closed = [], lines = NONE } = q.data ?? {}
  // one that nobody knows may be a delivery
  const rows = useMemo(() => (deliveredOnly ? lines.filter((l) => l.becomes === 'delivery' || l.becomes === 'unknown') : lines), [lines, deliveredOnly])
  return (
    <>
      <PageToolbar>
        <SelectField size="sm" aria-label="Closed day" placeholder="No day is closed" value={picked || (day ?? '')} onValueChange={setPicked} options={days.map((d) => ({ value: d, label: fmtDate(d) }))} />
        <ToolbarToggle pressed={deliveredOnly} onPressedChange={setDeliveredOnly}>
          Only deliveries
        </ToolbarToggle>
      </PageToolbar>
      <ErrorState error={q.error} what="The contracts that ended are missing" onRetry={() => void q.refetch()} />
      {not_closed.length > 0 && (
        <WarningAlert>
          <AlertTitle>Not everything is closed</AlertTitle>
          <AlertDescription>{notClosedInWords(not_closed)}</AlertDescription>
        </WarningAlert>
      )}
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="day-load.endings"
          label="Contracts that ended"
          title="Contracts that ended"
          schema={endingsSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={`${day} ${deliveredOnly}`}
          loading={q.isPending}
          defaultDensity="normal"
          footer={false}
          empty={q.data && day === null ? 'No day is closed yet' : lines.length > 0 ? 'Nothing is delivered' : `Nobody held a contract that ended on this day${not_closed.length > 0 ? ' in what is closed' : ''}`}
        />
      </div>
      <Note>What is delivered counts in our own positions from the next trading day. The broker may show it later.</Note>
    </>
  )
}
