// Index options: what everybody holds against the limits of the exchanges and of the desk, and the desk's own limits.
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { TabbedPage } from '@/workspace/TabbedPage'
import { LimitsTab } from './LimitsTab'
import { PositionsTab } from './PositionsTab'

export function IndexOptionsPage() {
  const user = useUser()
  const limits = { value: 'limits', label: 'Limits', content: <LimitsTab canChange={may(user, 'limits.write')} /> }
  return (
    <TabbedPage
      title="Index options"
      parts={[{ value: 'positions', label: 'Positions', content: <PositionsTab /> }, ...(may(user, 'positions.read.all') ? [limits] : [])]}
    />
  )
}
