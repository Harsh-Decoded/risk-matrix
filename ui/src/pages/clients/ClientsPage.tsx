// Whose trades count: the client list, who trades without being in it, and the broker accounts.
import { StatusBadge } from '@/components/app/badges'
import { fmtInt } from '@/lib/format'
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import type { ClientList } from '@/lib/server/types'
import { TabbedPage } from '@/workspace/TabbedPage'
import { AccountsTab } from './AccountsTab'
import { ClientsTab } from './ClientsTab'
import { useClientList, useUnknownTraders } from './data'
import { UnknownTab } from './UnknownTab'

const NOTHING: ClientList = { clients: [], accounts: [] }

export type PartProps = {
  list: ClientList & { isKnown: boolean; error: unknown; retry: () => void }
  canChange: boolean
}

export function ClientsPage() {
  const canChange = may(useUser(), 'clients.manage')
  const q = useClientList()
  const traders = useUnknownTraders()
  const unknown = traders.data?.unknown.length ?? 0
  const props: PartProps = { canChange, list: { ...(q.data ?? NOTHING), isKnown: q.data !== undefined, error: q.error, retry: () => void q.refetch() } }
  return (
    <TabbedPage
      title="Clients"
      parts={[
        { value: 'clients', label: 'Clients', content: <ClientsTab {...props} /> },
        {
          value: 'unknown',
          label: 'Not in the list',
          mark: unknown > 0 && <StatusBadge tone="warning">{fmtInt(unknown)}</StatusBadge>,
          content: <UnknownTab {...props} traders={traders} />,
        },
        { value: 'accounts', label: 'Broker accounts', content: <AccountsTab {...props} /> },
      ]}
    />
  )
}
