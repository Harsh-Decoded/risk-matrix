// The prices of the contracts in a list, asked again every second.
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { Quotes } from '@/lib/server/types'

export const useQuotes = (contracts: readonly number[]) =>
  useQuery({
    queryKey: ['quotes', contracts],
    queryFn: ({ signal }) => api<Quotes>(`/api/quotes?contracts=${contracts.join(',')}`, { signal }),
    enabled: contracts.length > 0,
    placeholderData: keepPreviousData,
    refetchInterval: 1_000,
  })
