// The alerts of a day, and that somebody has seen them.
import { useEffect } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useOpenAlerts } from '@/lib/live/live'
import { api } from '@/lib/server/api'
import { useChange } from '@/lib/server/change'
import type { Acknowledged, DayAlerts } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { inAlerts } from './rules'

const ALERTS = ['alerts'] as const

/** Of the newest day, unless one is named. */
export function useDayAlerts(day: string) {
  const client = useQueryClient()
  const open = useOpenAlerts()
  // the live connection says at once that something is new
  useEffect(() => {
    if (open) void client.invalidateQueries({ queryKey: ALERTS })
  }, [client, open])
  return useQuery({
    queryKey: [...ALERTS, day],
    queryFn: () => api<DayAlerts>(`/api/alerts${day && `?day=${day}`}`),
    // what other people acknowledge comes with this
    refetchInterval: 15_000,
  })
}

type Seen = { day: string; numbers: number[]; comment: string }
const acknowledge = (seen: Seen) => api<Acknowledged>('/api/alerts/acknowledge', { method: 'POST', json: seen })

export function useAcknowledge(onDone: () => void) {
  return useChange(ALERTS, acknowledge, ({ acknowledged, already }) => {
    const title = acknowledged === 0 ? 'Somebody else was faster' : `${inAlerts(acknowledged)} acknowledged`
    toast.push({ tone: 'info', title, body: already > 0 ? `${inAlerts(already)} had been acknowledged before.` : undefined })
    onDone()
  })
}
