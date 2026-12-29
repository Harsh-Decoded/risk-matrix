// The days on which the exchanges are closed, and the special sessions on such days.
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { TabbedPage } from '@/workspace/TabbedPage'
import { HolidaysTab } from './HolidaysTab'
import { SessionsTab } from './SessionsTab'

export function CalendarPage() {
  const canChange = may(useUser(), 'days.load')
  return (
    <TabbedPage
      title="Market calendar"
      parts={[
        { value: 'holidays', label: 'Holidays', content: <HolidaysTab /> },
        { value: 'sessions', label: 'Special sessions', content: <SessionsTab canChange={canChange} /> },
      ]}
    />
  )
}
