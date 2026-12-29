// The bell in the top bar: how many alerts wait for somebody to look at them. Beside the count, a message appears for
// alerts that have just been raised, unless the page Alerts shows them anyway or the user has switched the messages off.
import { useEffect, useRef } from 'react'
import { useLocation } from '@tanstack/react-router'
import { BellIcon } from 'lucide-react'
import { CountBadge } from '@/components/app/badges'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { useLatest } from '@/hooks/use-latest'
import { useOpenAlerts } from '@/lib/live/live'
import { useAlertMessages } from '@/lib/prefs'
import { useWaitingAlerts } from '@/lib/server/alerts'
import type { Alert } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { workspace } from '@/workspace/controller'
import { keysOf, messageAbout, newAmong, waitingInWords } from './newAlerts'

const PATH = '/alerts'
/** Alerts that come within this time share a message. */
const GATHERED_MS = 10_000

function useMessages(isWanted: boolean) {
  const open = useOpenAlerts()
  const wanted = useLatest(isWanted)
  const before = useRef<ReadonlySet<string> | null>(null)
  const gathered = useRef<Alert[]>([])
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  useEffect(() => () => clearTimeout(timer.current), [])
  useEffect(() => {
    const known = before.current
    before.current = open && keysOf(open)
    // what was open before this page was loaded is not new
    if (!open || !known) return
    gathered.current.push(...newAmong(open, known))
    const say = () => {
      timer.current = undefined
      const alerts = gathered.current.splice(0)
      if (alerts.length === 0 || !wanted.current) return
      toast.push(messageAbout(alerts))
      timer.current = setTimeout(say, GATHERED_MS)
    }
    if (timer.current === undefined) say()
  }, [open, wanted])
}

export function AlertBell() {
  const { pathname } = useLocation()
  const [hasMessages] = useAlertMessages()
  useMessages(hasMessages && pathname !== PATH)
  const { waiting, isPending } = useWaitingAlerts()
  const count = waiting && waiting.breaches + waiting.warnings
  const name = isPending ? 'Alerts' : waitingInWords(waiting)
  return (
    <Tooltip>
      <TooltipTrigger render={<Button variant="ghost" size="icon-lg" className="relative" aria-label={name} onClick={() => workspace.open(PATH)} />}>
        <BellIcon />
        {!isPending && count !== 0 && <CountBadge count={count} tone={waiting?.breaches ? 'destructive' : 'warning'} />}
      </TooltipTrigger>
      <TooltipContent>{name}</TooltipContent>
    </Tooltip>
  )
}
