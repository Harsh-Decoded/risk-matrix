// Risk control: the limits of the clients, how much of them is used now, and the funds that some of them are a share of.
import { useState } from 'react'
import { TabsContent, TabsList, TabsTrigger, Tabs } from '@/components/ui/tabs'
import { Separator } from '@/components/ui/separator'
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { PageToolbar } from '@/workspace/PageToolbar'
import { FundsTab } from './FundsTab'
import { LimitsTab } from './LimitsTab'
import { UsesTab } from './UsesTab'

const TABS = [
  { value: 'limits', label: 'Limits', component: LimitsTab },
  { value: 'uses', label: 'Use of limits', component: UsesTab },
  { value: 'funds', label: 'Funds', component: FundsTab },
] as const

export type TabProps = { canChange: boolean }

export function RiskControlPage() {
  const canChange = may(useUser(), 'limits.write')
  const [tab, setTab] = useState<string>(TABS[0].value)
  return (
    <Tabs value={tab} onValueChange={(v) => setTab(String(v))} className="h-full min-h-0 gap-0">
      <h1 className="sr-only">Risk control</h1>
      <PageToolbar>
        <TabsList aria-label="Parts of risk control">
          {TABS.map(({ value, label }) => (
            <TabsTrigger key={value} value={value}>
              {label}
            </TabsTrigger>
          ))}
        </TabsList>
        <Separator orientation="vertical" />
      </PageToolbar>
      {TABS.map(({ value, component: Part }) => (
        // the table inside takes the focus, so the panel itself is no stop of the Tab key
        <TabsContent key={value} value={value} tabIndex={-1} className="flex min-h-0 flex-col gap-2 p-2">
          <Part canChange={canChange} />
        </TabsContent>
      ))}
    </Tabs>
  )
}
