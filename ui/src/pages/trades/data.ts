// The trades of the day and the state of the order systems, asked for again and again while a page shows them.
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { DayTrades, OrderSystems } from '@/lib/server/types'
import { NO_TRADES, readOn, type TradeList } from './rules'

const TRADES = ['trades'] as const

/** Every trade that the user may see. While `isFollowing`, new ones come by themselves. */
export function useDayTrades(isFollowing: boolean) {
  const client = useQueryClient()
  return useQuery({
    queryKey: TRADES,
    queryFn: ({ signal }) => readOn(client.getQueryData<TradeList>(TRADES) ?? NO_TRADES, (path) => api<DayTrades>(path, { signal })),
    refetchInterval: isFollowing ? 2_000 : false,
    refetchOnWindowFocus: isFollowing,
    // the rows are compared already, and there can be very many
    structuralSharing: false,
  })
}

export function useOrderSystems() {
  return useQuery({ queryKey: ['order-systems'], queryFn: () => api<OrderSystems>('/api/order-systems'), refetchInterval: 5_000 })
}
