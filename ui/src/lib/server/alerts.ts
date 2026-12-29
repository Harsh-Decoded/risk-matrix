// How many alerts wait for somebody to look at them.
import { useEffect } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useOpenAlerts } from '@/lib/live/live'
import { api } from './api'
import type { WaitingAlerts } from './types'

/** Begins like the key of the lists of alerts, so acknowledging one renews the count too. */
const WAITING = ['alerts', 'waiting'] as const

/** null while nobody knows, also when the last question failed: an old count could hide a breach. */
export function useWaitingAlerts(): { waiting: WaitingAlerts | null; isPending: boolean } {
  const client = useQueryClient()
  const open = useOpenAlerts()
  // the live connection says at once that something is new
  useEffect(() => {
    if (open) void client.invalidateQueries({ queryKey: WAITING })
  }, [client, open])
  // what other people acknowledge comes with the next one
  const { data, isError, isPending } = useQuery({ queryKey: WAITING, queryFn: () => api<WaitingAlerts>('/api/alerts/waiting'), refetchInterval: 15_000 })
  return { waiting: isError ? null : (data ?? null), isPending }
}
