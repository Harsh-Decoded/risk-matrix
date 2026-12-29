// Limits and funds as the server has them, and their changes. Every change says what the person saw, so nobody undoes the
// work of somebody else without noticing.
import { useQuery } from '@tanstack/react-query'
import { api, ApiError } from '@/lib/server/api'
import { useChange } from '@/lib/server/change'
import type { BrokerAccountNames, ClientFundsList, LimitFields, Limits } from '@/lib/server/types'

const LIMITS = ['limits'] as const
const FUNDS = ['funds'] as const

export const useLimits = () => useQuery({ queryKey: LIMITS, queryFn: () => api<Limits>('/api/limits') })
export const useFunds = () => useQuery({ queryKey: FUNDS, queryFn: () => api<ClientFundsList>('/api/funds') })
export const useBrokerAccountNames = () => useQuery({ queryKey: ['broker-account-names'], queryFn: () => api<BrokerAccountNames>('/api/broker-account-names'), staleTime: 60_000 })

/** Without `was` the line is new, without `now` it goes away. */
export type LimitChange = { was: LimitFields | null; now: LimitFields | null }
const changeLimits = (change: LimitChange) => api('/api/limits', { method: 'PUT', json: change })
export const useLimitChange = (onDone: (change: LimitChange) => void) => useChange(LIMITS, changeLimits, (_, change) => onDone(change))

/** Without `now` the amount of the list counts again. */
export type FundsChange = { client: string; day: string; was: string | null; now: string | null }
const changeFunds = (change: FundsChange) => api('/api/funds', { method: 'PUT', json: change })
export const useFundsChange = (onDone: (change: FundsChange) => void) => useChange(FUNDS, changeFunds, (_, change) => onDone(change))

/** Somebody else was faster. By now the new state has come. */
export const isOvertaken = (error: unknown) => error instanceof ApiError && error.code === 'changed_meanwhile'

/** What the server says about one field of the form. */
export const faultOf = (error: unknown, field: string) => (error instanceof ApiError && error.field === field ? error.message : null)
