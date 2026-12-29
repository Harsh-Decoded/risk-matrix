// The ban period: the banned stocks with everybody who holds them, those near a ban, and the desk's own bans.
import { ErrorState } from '@/components/app/states'
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { TabbedPage } from '@/workspace/TabbedPage'
import { BannedTab } from './BannedTab'
import { useBans } from './data'
import { NearTab } from './NearTab'
import { OwnTab } from './OwnTab'

export function BansPage() {
  const canChange = may(useUser(), 'limits.write')
  const q = useBans()
  const failure = <ErrorState error={q.error} what="The bans are missing" onRetry={() => void q.refetch()} />
  return (
    <TabbedPage
      title="Ban period"
      parts={[
        { value: 'banned', label: 'Banned stocks', content: <>{failure}<BannedTab bans={q.data} /></> },
        { value: 'near', label: 'Near a ban', content: <>{failure}<NearTab bans={q.data} /></> },
        { value: 'own', label: 'Banned by the desk', content: <>{failure}<OwnTab bans={q.data} canChange={canChange} /></> },
      ]}
    />
  )
}
