// Margins: of every client now, where they are concentrated, the peaks of a day, deliveries, and the broker accounts.
import { useState } from 'react'
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { MarginStepsDialog } from '@/workspace/MarginSteps'
import { TabbedPage } from '@/workspace/TabbedPage'
import { AccountsTab } from './AccountsTab'
import { ClientsTab } from './ClientsTab'
import { DeliveryTab } from './DeliveryTab'
import { PeaksTab } from './PeaksTab'
import { UnderlyingsTab } from './UnderlyingsTab'

export function MarginsPage() {
  const seesEverybody = may(useUser(), 'positions.read.all')
  const [code, setCode] = useState<string | null>(null)
  const accounts = { value: 'accounts', label: 'Broker accounts', content: <AccountsTab onSteps={setCode} /> }
  return (
    <>
      <TabbedPage
        title="Margins"
        parts={[
          { value: 'clients', label: 'Clients', content: <ClientsTab onSteps={setCode} /> },
          { value: 'underlyings', label: 'Underlyings', content: <UnderlyingsTab onSteps={setCode} /> },
          { value: 'peaks', label: 'Peaks', content: <PeaksTab /> },
          { value: 'delivery', label: 'Delivery', content: <DeliveryTab /> },
          ...(seesEverybody ? [accounts] : []),
        ]}
      />
      <MarginStepsDialog code={code} onClose={() => setCode(null)} />
    </>
  )
}
