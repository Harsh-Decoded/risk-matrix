// Trading on a day that would be closed, or at other hours than usual. Everybody sees the sessions.
import { DeskLinesTab } from '@/workspace/DeskLinesTab'
import { SessionDialog } from './SessionDialog'
import { sessionInWords, sessionKey, sessionName } from './sessions'
import { sessionsSchema } from './schema'

export function SessionsTab({ canChange }: { canChange: boolean }) {
  return (
    <DeskLinesTab
      path="/api/special-sessions"
      noun="session"
      gridId="calendar.sessions"
      title="Special trading sessions"
      schema={sessionsSchema}
      keyOf={sessionKey}
      nameOf={sessionName}
      inWords={sessionInWords}
      afterwards="The day then follows the usual calendar again."
      empty="No special session is known"
      note="A session makes its day a trading day for its segments, with its own hours. The files of the day are then loaded by themselves. A new list on the server takes the place of all sessions."
      canChange={canChange}
      dialog={SessionDialog}
    />
  )
}
