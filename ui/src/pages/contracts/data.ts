// What one lot of a contract needs as margin.
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { ContractSearch } from '@/lib/server/contracts'
import type { LotMargins } from '@/lib/server/types'

/** Of the present day. Prices move, so it is asked again and again. */
export const useLotMargins = (search: Omit<ContractSearch, 'day'>) =>
  useQuery({
    queryKey: ['lot-margins', search],
    queryFn: ({ signal }) => api<LotMargins>(`/api/lot-margins?${new URLSearchParams(search)}`, { signal }),
    placeholderData: keepPreviousData,
    refetchInterval: 10_000,
  })
