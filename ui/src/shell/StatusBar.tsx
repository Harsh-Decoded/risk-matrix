// The status bar: the clock, always in India time. Shown or hidden from the profile menu.
import { useEffect, useState } from 'react'
import { fmtClock } from '@/lib/format'

function Clock() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(id)
  }, [])
  return <span className="font-mono">{fmtClock(now)}</span>
}

export function StatusBar() {
  return (
    <footer
      data-region="status"
      aria-label="Status bar"
      className="flex h-(--status-height) shrink-0 items-center gap-2 overflow-hidden bg-sidebar px-2 text-xs text-sidebar-foreground"
    >
      <div className="ml-auto flex items-center gap-1">
        <Clock />
      </div>
    </footer>
  )
}
