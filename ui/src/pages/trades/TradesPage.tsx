// The trades of the day, and for the desk how far the files of the order systems are read.
import { useState } from 'react'
import { Separator } from '@/components/ui/separator'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { PageToolbar } from '@/workspace/PageToolbar'
import { SystemsTab } from './SystemsTab'
import { TradesTab } from './TradesTab'

const TABS = [
  { value: 'trades', label: 'Trades', component: TradesTab },
  { value: 'systems', label: 'Order systems', component: SystemsTab },
] as const

export function TradesPage() {
  const seesSystems = may(useUser(), 'positions.read.all')
  const [tab, setTab] = useState<string>(TABS[0].value)
  const shown = TABS.filter((t) => t.value !== 'systems' || seesSystems)
  return (
    <Tabs value={tab} onValueChange={(v) => setTab(String(v))} className="h-full min-h-0 gap-0">
      <h1 className="sr-only">Trades</h1>
      {shown.length > 1 && (
        <PageToolbar>
          <TabsList aria-label="Parts of the page">
            {shown.map(({ value, label }) => (
              <TabsTrigger key={value} value={value}>
                {label}
              </TabsTrigger>
            ))}
          </TabsList>
          <Separator orientation="vertical" />
        </PageToolbar>
      )}
      {shown.map(({ value, component: Part }) => (
        // the table inside takes the focus, so the panel itself is no stop of the Tab key
        <TabsContent key={value} value={value} tabIndex={-1} className="flex min-h-0 flex-col gap-2 p-2">
          <Part />
        </TabsContent>
      ))}
    </Tabs>
  )
}
