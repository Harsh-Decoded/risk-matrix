// The client list. Enter or a double click changes a client.
import { useCallback, useState } from 'react'
import { FileUpIcon, PencilIcon, PlusIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import type { ClientFields } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { ClientDialog } from './ClientDialog'
import type { PartProps } from './ClientsPage'
import { ListDialog } from './ListDialog'
import { NEW_CLIENT } from './rules'
import { clientsSchema } from './schema'

export const clientKey = (r: ClientFields) => r.code

export function ClientsTab({ list, canChange }: PartProps) {
  const { clients, accounts } = list
  const [open, setOpen] = useState<{ was: ClientFields | null } | 'list' | null>(null)
  const edit = useCallback((was: ClientFields) => setOpen({ was }), [])
  const rowMenu = useCallback((was: ClientFields): RowAction[] => [{ label: 'Change client', icon: PencilIcon, onSelect: () => edit(was) }], [edit])
  const close = () => setOpen(null)
  return (
    <>
      {canChange && (
        <PageToolbar>
          <Button variant="ghost" size="sm" onClick={() => setOpen({ was: null })}>
            <PlusIcon data-icon="inline-start" />
            New client
          </Button>
          <Button variant="ghost" size="sm" onClick={() => setOpen('list')}>
            <FileUpIcon data-icon="inline-start" />
            Load a list
          </Button>
        </PageToolbar>
      )}
      <ErrorState error={list.error} what="The client list is missing" onRetry={list.retry} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="clients.list"
          label="Clients"
          schema={clientsSchema}
          data={clients}
          rowKey={clientKey}
          loading={!list.isKnown}
          defaultDensity="normal"
          footer={false}
          onRowClick={canChange ? edit : undefined}
          rowMenu={canChange ? rowMenu : undefined}
          empty="The client list is empty"
        />
      </div>
      <Note>A new client list in the folder of the server takes the place of what was changed here, for every client that it names.</Note>
      {open === 'list' && <ListDialog list="clients" onClose={close} />}
      {open && open !== 'list' && <ClientDialog was={open.was} start={open.was ?? NEW_CLIENT} clients={clients} accounts={accounts} onClose={close} />}
    </>
  )
}
