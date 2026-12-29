// The funds as the server has them, and their changes. Every change says what the person saw, so nobody undoes the work of
// somebody else without noticing.
import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import { useChange } from '@/lib/server/change'
import type { ClientFundsList } from '@/lib/server/types'

const FUNDS = ['funds'] as const

export const useFunds = () => useQuery({ queryKey: FUNDS, queryFn: () => api<ClientFundsList>('/api/funds') })

/** Without `now` the amount of the list counts again. */
export type FundsChange = { client: string; day: string; was: string | null; now: string | null }
const changeFunds = (change: FundsChange) => api('/api/funds', { method: 'PUT', json: change })
export const useFundsChange = (onDone: (change: FundsChange) => void) => useChange(FUNDS, changeFunds, (_, change) => onDone(change))
