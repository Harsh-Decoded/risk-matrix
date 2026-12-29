// What each client has with the broker, from the list of the day, and what the broker adds. The addition can be set here
// for the day. Enter or a double click changes it.
import { useCallback, useState } from 'react'
import { PencilIcon } from 'lucide-react'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { fmtDate } from '@/lib/format'
import type { ClientFunds } from '@/lib/server/types'
import { useFunds } from './data'
import { FundsDialog } from './FundsDialog'
import type { TabProps } from './RiskControlPage'
import { fundsSchema } from './schema'

const NOBODY: ClientFunds[] = []
const rowKey = (r: ClientFunds) => r.code

export function FundsTab({ canChange }: TabProps) {
  const q = useFunds()
  const [open, setOpen] = useState<string | null>(null)
  const { day = null, list_of: listOf = null, clients = NOBODY } = q.data ?? {}
  const client = clients.find((c) => c.code === open)
  const edit = useCallback((r: ClientFunds) => setOpen(r.code), [])
  const rowMenu = useCallback((r: ClientFunds): RowAction[] => [{ label: 'Set ad hoc funds', icon: PencilIcon, onSelect: () => edit(r) }], [edit])
  return (
    <>
      <ErrorState error={q.error} what="The funds are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="risk.funds"
          label="Clients"
          title="Funds"
          schema={fundsSchema}
          data={clients}
          rowKey={rowKey}
          loading={q.isPending}
          defaultDensity="normal"
          onRowClick={canChange ? edit : undefined}
          rowMenu={canChange ? rowMenu : undefined}
          empty={q.data?.day === null ? 'No trading day is loaded yet' : 'The client list is empty'}
        />
      </div>
      {day && (
        <Note>
          Funds for {fmtDate(day)}, {listOf ? `from the list of ${fmtDate(listOf)}` : 'without a list'}. Ad hoc funds that are set here count for this day only.
        </Note>
      )}
      {client && day && <FundsDialog client={client} day={day} onClose={() => setOpen(null)} />}
    </>
  )
}
