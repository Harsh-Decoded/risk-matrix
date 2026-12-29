// The broker accounts, and how many clients trade under each.
import { useCallback, useMemo, useState } from 'react'
import { FileUpIcon, PencilIcon, PlusIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ErrorState } from '@/components/app/states'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import type { AccountFields } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { AccountDialog } from './AccountDialog'
import type { PartProps } from './ClientsPage'
import { ListDialog } from './ListDialog'
import { clientsByAccount } from './rules'
import { accountsSchema } from './schema'

const accountKey = (r: AccountFields) => r.code

export function AccountsTab({ list, canChange }: PartProps) {
  const { clients, accounts } = list
  const [open, setOpen] = useState<{ was: AccountFields | null } | 'list' | null>(null)
  const schema = useMemo(() => accountsSchema(clientsByAccount(clients)), [clients])
  const edit = useCallback((was: AccountFields) => setOpen({ was }), [])
  const rowMenu = useCallback((was: AccountFields): RowAction[] => [{ label: 'Change account', icon: PencilIcon, onSelect: () => edit(was) }], [edit])
  const close = () => setOpen(null)
  return (
    <>
      {canChange && (
        <PageToolbar>
          <Button variant="ghost" size="sm" onClick={() => setOpen({ was: null })}>
            <PlusIcon data-icon="inline-start" />
            New account
          </Button>
          <Button variant="ghost" size="sm" onClick={() => setOpen('list')}>
            <FileUpIcon data-icon="inline-start" />
            Load a list
          </Button>
        </PageToolbar>
      )}
      <ErrorState error={list.error} what="The broker accounts are missing" onRetry={list.retry} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="clients.accounts"
          label="Broker accounts"
          schema={schema}
          data={accounts}
          rowKey={accountKey}
          loading={!list.isKnown}
          defaultDensity="normal"
          footer={false}
          onRowClick={canChange ? edit : undefined}
          rowMenu={canChange ? rowMenu : undefined}
          empty="No client trades under another broker"
        />
      </div>
      {open === 'list' && <ListDialog list="broker-accounts" onClose={close} />}
      {open && open !== 'list' && <AccountDialog was={open.was} accounts={accounts} onClose={close} />}
    </>
  )
}
