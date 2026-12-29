// The ban lists and who holds the banned stocks, asked for again and again while the page shows them, and the desk's own
// bans.
import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import { useChange } from '@/lib/server/change'
import type { Bans } from '@/lib/server/types'

const BANS = ['bans'] as const

export const useBans = () => useQuery({ queryKey: BANS, queryFn: () => api<Bans>('/api/bans'), refetchInterval: 2_000 })

export type OwnBanChange = { symbol: string; is_banned: boolean }
const changeOwn = (change: OwnBanChange) => api('/api/bans', { method: 'PUT', json: change })
export const useOwnBanChange = (onDone: (change: OwnBanChange) => void) => useChange(BANS, changeOwn, (_, change) => onDone(change))
