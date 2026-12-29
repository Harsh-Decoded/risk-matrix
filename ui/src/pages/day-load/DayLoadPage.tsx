// What is loaded of a trading day and what is missing, what it was opened with, and what the server did by itself.
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { TabbedPage } from '@/workspace/TabbedPage'
import { EndingsTab } from './EndingsTab'
import { FilesTab } from './FilesTab'
import { OpeningTab } from './OpeningTab'
import { RunsTab } from './RunsTab'

export function DayLoadPage() {
  const canLoad = may(useUser(), 'days.load')
  return (
    <TabbedPage
      title="Day load"
      parts={[
        { value: 'files', label: 'Files of a day', content: <FilesTab canLoad={canLoad} /> },
        { value: 'opening', label: 'Opening positions', content: <OpeningTab canLoad={canLoad} /> },
        { value: 'endings', label: 'Contracts that ended', content: <EndingsTab /> },
        { value: 'runs', label: 'Runs', content: <RunsTab /> },
      ]}
    />
  )
}
