import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import { useChange } from '@/lib/server/change'
import type { DayLoad, Endings, LoadRequest, OpeningCheck, Runs } from '@/lib/server/types'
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

/**
 * The broker's file against our own count. The server works it out when it is asked, so it is asked again only when
 * something was loaded or a wish has ended.
 */
export const useOpening = (day: string, loadedAt: string | null, request: LoadRequest | null) =>
  useQuery({
    queryKey: ['opening', day, loadedAt, request?.ended_at ?? null],
    queryFn: ({ signal }) => api<OpeningCheck>(`/api/opening?${new URLSearchParams({ day })}`, { signal }),
    enabled: day !== '',
    placeholderData: (old) => (old?.day === day ? old : undefined),
  })
export const useOpenFromOwn = (onDone: () => void) => useChange(DAY, (day: string) => api('/api/opening', { method: 'POST', json: { day } }), onDone)

/** `day` may be empty: the newest closed one. */
export const useEndings = (day: string) =>
  useQuery({ queryKey: ['endings', day], queryFn: ({ signal }) => api<Endings>(`/api/endings?${new URLSearchParams(day && { day })}`, { signal }), placeholderData: keepPreviousData })

export type LoadWish = { day: string; is_doubtful: boolean }
export const useLoad = (onDone: () => void) => useChange(DAY, (wish: LoadWish) => api('/api/day-load', { method: 'POST', json: wish }), onDone)

export const useRuns = () => useQuery({ queryKey: ['runs'], queryFn: () => api<Runs>('/api/runs'), refetchInterval: 5_000 })
