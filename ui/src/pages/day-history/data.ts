import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { ClientHistory, DayHistory, HeldAtClose } from '@/lib/server/types'

/** Days may be empty: the month of the newest day that is over, until that day. `client` may be empty: everybody. */
export type WhichDays = { first: string; last: string; client: string }
export const ALL: WhichDays = { first: '', last: '', client: '' }
/** `day` may be empty: the newest closed one. */
export type WhichHeld = { day: string; client: string }

const query = (of: Record<string, string>) => new URLSearchParams(Object.entries(of).filter(([, value]) => value !== ''))

export const useDayHistory = (which: WhichDays) =>
  useQuery({
    queryKey: ['day-history', which],
    queryFn: ({ signal }) => api<DayHistory>(`/api/results?${query(which)}`, { signal }),
    placeholderData: keepPreviousData,
  })

export const useClientHistory = (which: WhichDays) =>
  useQuery({
    queryKey: ['client-history', which],
    queryFn: ({ signal }) => api<ClientHistory>(`/api/results/clients?${query(which)}`, { signal }),
    placeholderData: keepPreviousData,
  })

export const useHeld = (which: WhichHeld) =>
  useQuery({
    queryKey: ['held-at-close', which],
    queryFn: ({ signal }) => api<HeldAtClose>(`/api/results/positions?${query(which)}`, { signal }),
    placeholderData: keepPreviousData,
  })
