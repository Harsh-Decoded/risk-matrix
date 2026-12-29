import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import { useChange } from '@/lib/server/change'
import type { DayLoad, Runs } from '@/lib/server/types'
import { isUnderWay } from './rules'

const DAY = ['day-load']

/** `day` may be empty: the first one that can be loaded now. */
export const useDayLoad = (day: string) =>
  useQuery({
    queryKey: [...DAY, day],
    queryFn: ({ signal }) => api<DayLoad>(`/api/day-load?${new URLSearchParams(day && { day })}`, { signal }),
    placeholderData: keepPreviousData,
    refetchInterval: ({ state: { data } }) => (isUnderWay(data?.request ?? null) ? 1_000 : 5_000),
  })

export type LoadWish = { day: string; is_doubtful: boolean }
export const useLoad = (onDone: () => void) => useChange(DAY, (wish: LoadWish) => api('/api/day-load', { method: 'POST', json: wish }), onDone)

export const useRuns = () => useQuery({ queryKey: ['runs'], queryFn: () => api<Runs>('/api/runs'), refetchInterval: 5_000 })
