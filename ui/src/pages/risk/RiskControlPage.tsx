// Risk control: the limits of the clients, how much of them is used now, the desk's own rules, and the funds
// that some of them are a share of.
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { TabbedPage } from '@/workspace/TabbedPage'
import { FundsTab } from './FundsTab'
import { LimitsTab } from './LimitsTab'
import { RulesTab } from './RulesTab'
import { UsesTab } from './UsesTab'

export function RiskControlPage() {
  const canChange = may(useUser(), 'limits.write')
  return (
    <TabbedPage
      title="Risk control"
      parts={[
        { value: 'limits', label: 'Limits', content: <LimitsTab canChange={canChange} /> },
        { value: 'uses', label: 'Use of limits', content: <UsesTab /> },
        { value: 'rules', label: 'Rules', content: <RulesTab canChange={canChange} /> },
        { value: 'funds', label: 'Funds', content: <FundsTab canChange={canChange} /> },
      ]}
    />
  )
}
