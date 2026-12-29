import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { DayHistory, HeldAtClose } from '@/lib/server/types'

/** Days may be empty: the month of the newest closed day until that day. `client` may be empty: everybody. */
export type WhichDays = { first: string; last: string; client: string }
/** `day` may be empty: the newest closed one. */
export type WhichHeld = { day: string; client: string }

const query = (of: Record<string, string>) => new URLSearchParams(Object.entries(of).filter(([, value]) => value !== ''))

export const useDayHistory = (which: WhichDays) =>
  useQuery({
    queryKey: ['day-history', which],
    queryFn: ({ signal }) => api<DayHistory>(`/api/results?${query(which)}`, { signal }),
    placeholderData: keepPreviousData,
  })

export const useHeld = (which: WhichHeld) =>
  useQuery({
    queryKey: ['held-at-close', which],
    queryFn: ({ signal }) => api<HeldAtClose>(`/api/results/positions?${query(which)}`, { signal }),
    placeholderData: keepPreviousData,
  })
