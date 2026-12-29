// Margins that do not travel with the live figures: what was kept of a day, and deliveries.
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { Deliveries, KeptMargins } from '@/lib/server/types'

/** `day` may be empty: the present one. `segment` may be empty: all of them together. */
export type WhichMargins = { day: string; segment: string }

export const useKeptMargins = ({ day, segment }: WhichMargins) =>
  useQuery({
    queryKey: ['kept-margins', day, segment],
    queryFn: ({ signal }) => api<KeptMargins>(`/api/kept-margins?${new URLSearchParams({ ...(day && { day }), segment })}`, { signal }),
    placeholderData: keepPreviousData,
    // only the present day still changes
    refetchInterval: ({ state: { data } }) => (data && data.day !== data.days[0] ? false : 15_000),
  })

export const useDeliveries = () => useQuery({ queryKey: ['deliveries'], queryFn: () => api<Deliveries>('/api/deliveries'), refetchInterval: 5_000 })
