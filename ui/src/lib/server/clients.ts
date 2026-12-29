// The clients that the user may see, and the broker accounts, by code and name.
import { useQuery } from '@tanstack/react-query'
import { api } from './api'
import type { BrokerAccountNames, ClientNames } from './types'

/** What is read under this key is read again after a change of the client list. */
export const CLIENTS = ['clients'] as const

export function useClientNames(isWanted = true) {
  return useQuery({ queryKey: [...CLIENTS, 'names'], queryFn: () => api<ClientNames>('/api/client-names'), staleTime: 60_000, enabled: isWanted })
}

export function useBrokerAccountNames() {
  return useQuery({ queryKey: [...CLIENTS, 'account-names'], queryFn: () => api<BrokerAccountNames>('/api/broker-account-names'), staleTime: 60_000 })
}
