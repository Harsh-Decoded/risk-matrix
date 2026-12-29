// The status bar: whether live figures come, and the clock, always in India time. Shown or hidden from the profile menu.
import { useEffect, useState } from 'react'
import { StatusBadge } from '@/components/app/badges'
import { fmtClock } from '@/lib/format'
import { useLink } from '@/lib/live/live'

function Clock() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(id)
  }, [])
  return <span className="font-mono">{fmtClock(now)}</span>
}

/** What is wrong stands above the page; here is only that something is. */
function LiveState() {
  const { isOpen, problem } = useLink()
  if (problem) return <StatusBadge tone="destructive">Figures stand still</StatusBadge>
  return isOpen ? <StatusBadge tone="success">Live</StatusBadge> : <StatusBadge tone="neutral">Connecting</StatusBadge>
}

export function StatusBar() {
  return (
    <footer
      data-region="status"
      aria-label="Status bar"
      className="flex h-(--status-height) shrink-0 items-center gap-2 overflow-hidden bg-sidebar px-2 text-xs text-sidebar-foreground"
    >
      <LiveState />
      <div className="ml-auto flex items-center gap-1">
        <Clock />
      </div>
    </footer>
  )
}
