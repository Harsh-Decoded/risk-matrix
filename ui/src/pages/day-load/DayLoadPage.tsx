// What is loaded of a trading day and what is missing, and what the server did by itself.
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { TabbedPage } from '@/workspace/TabbedPage'
import { FilesTab } from './FilesTab'
import { RunsTab } from './RunsTab'

export function DayLoadPage() {
  const canLoad = may(useUser(), 'days.load')
  return (
    <TabbedPage
      title="Day load"
      parts={[
        { value: 'files', label: 'Files of a day', content: <FilesTab canLoad={canLoad} /> },
        { value: 'runs', label: 'Runs', content: <RunsTab /> },
      ]}
    />
  )
}
