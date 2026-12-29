// The contracts of the loaded days. The server searches, because there are far too many for a page.
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { ContractDay, Contracts, LotMargins } from '@/lib/server/types'

/** The days that can be asked for, and how many contracts each segment has on one of them. Without `day` the present one. */
export const useContractDay = (day: string) =>
  useQuery({ queryKey: ['contract-day', day], queryFn: () => api<ContractDay>(`/api/contracts/day${day && `?day=${day}`}`), placeholderData: keepPreviousData, staleTime: 60_000 })

/** `segment` may be empty: all of them. */
export type ContractSearch = { day: string; segment: string; words: string }

export const useContracts = (search: ContractSearch) =>
  useQuery({
    queryKey: ['contracts', search],
    queryFn: ({ signal }) => api<Contracts>(`/api/contracts?${new URLSearchParams(search)}`, { signal }),
    enabled: search.day !== '',
    placeholderData: keepPreviousData,
    staleTime: 60_000,
  })

/** Of the present day. Prices move, so it is asked again and again. */
export const useLotMargins = (search: Omit<ContractSearch, 'day'>) =>
  useQuery({
    queryKey: ['lot-margins', search],
    queryFn: ({ signal }) => api<LotMargins>(`/api/lot-margins?${new URLSearchParams(search)}`, { signal }),
    placeholderData: keepPreviousData,
    refetchInterval: 10_000,
  })
