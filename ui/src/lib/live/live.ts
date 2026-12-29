// The live connection of this tab, and how components read it.
import { useEffect } from 'react'
import { api, session } from '@/lib/server/api'
import type { SignedInUser } from '@/lib/server/types'
import { useStore } from '@/lib/store'
import type { Picture } from './book'
import { LiveConnection, type Link } from './connection'

const live = new LiveConnection({
  connect: () => new WebSocket(`${window.location.protocol === 'https:' ? 'wss' : 'ws'}://${window.location.host}/api/live`),
  // when the session is over, the answer to any request ends it here too
  check: () => void api<SignedInUser>('/api/session').catch(() => undefined),
  signedOut: () => session.end(),
  soon: (draw) => void requestAnimationFrame(draw),
})

function follow() {
  if (session.get()) live.start()
  else live.stop()
}
session.subscribe(follow)
follow()

/** Every position, client and contract that the user may see. The server sends them while a page asks. */
export function useBook(): Picture {
  useEffect(() => live.readBook(), [])
  return useStore(live.picture)
}

/** The same for once, while something else keeps the server sending. */
export const bookNow = (): Picture => live.picture.get()

/** Every alert that has not ended; nothing before the server has said it. */
export const useOpenAlerts = () => useStore(live.alerts)

export const useLink = (): Link => useStore(live.link)
