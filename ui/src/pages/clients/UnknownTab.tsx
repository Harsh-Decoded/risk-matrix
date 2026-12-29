// Trade IDs with trades or opening positions that no client has. Nobody sees their risk until somebody says whose they are.
import { useCallback, useState } from 'react'
import { UserPlusIcon, UserRoundCheckIcon } from 'lucide-react'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import type { ClientFields, UnknownTrader } from '@/lib/server/types'
import { ClientDialog } from './ClientDialog'
import type { PartProps } from './ClientsPage'
import type { useUnknownTraders } from './data'
import { OwnerDialog } from './OwnerDialog'
import { clientFor, withTradeId } from './rules'
import { unknownSchema } from './schema'

const NOBODY: UnknownTrader[] = []
const traderKey = (r: UnknownTrader) => r.id

type Open = { owner: string } | { was: ClientFields | null; start: ClientFields }

export function UnknownTab({ list, canChange, traders }: PartProps & { traders: ReturnType<typeof useUnknownTraders> }) {
  const { clients, accounts } = list
  const [open, setOpen] = useState<Open | null>(null)
  const add = useCallback((r: UnknownTrader) => setOpen({ was: null, start: clientFor(r.id, clients) }), [clients])
  const rowMenu = useCallback(
    (r: UnknownTrader): RowAction[] => [
      { label: 'New client with this ID', icon: UserPlusIcon, onSelect: () => add(r) },
      { label: 'Give the ID to a client', icon: UserRoundCheckIcon, onSelect: () => setOpen({ owner: r.id }) },
    ],
    [add],
  )
  const close = () => setOpen(null)
  return (
    <>
      <ErrorState error={traders.error} what="The unknown trade IDs are missing" onRetry={() => void traders.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="clients.unknown"
          label="Unknown traders"
          schema={unknownSchema}
          data={traders.data?.unknown ?? NOBODY}
          rowKey={traderKey}
          loading={!traders.data}
          defaultDensity="normal"
          footer={false}
          onRowClick={canChange ? add : undefined}
          rowMenu={canChange ? rowMenu : undefined}
          empty="Everybody who trades is in the client list"
        />
      </div>
      <Note>
        Trades and opening positions under these IDs are kept, and count for no client until an ID is given to one.
        {canChange && ' Enter makes a new client. The menu of a row can give the ID to a client that is there already.'}
      </Note>
      {open && 'owner' in open && <OwnerDialog id={open.owner} clients={clients} onPick={(was) => setOpen({ was, start: withTradeId(was, open.owner) })} onClose={close} />}
      {open && 'start' in open && <ClientDialog was={open.was} start={open.start} clients={clients} accounts={accounts} onClose={close} />}
    </>
  )
}
