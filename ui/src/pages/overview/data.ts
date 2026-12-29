// The days of the present month that are over.
import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { MonthResults } from '@/lib/server/types'

/** `day` is the present one: with the next, another day is over. */
export const useMonthResults = (day: string) =>
  useQuery({ queryKey: ['month-results', day], queryFn: () => api<MonthResults>('/api/results/month'), enabled: day !== '', refetchInterval: 5 * 60_000 })
