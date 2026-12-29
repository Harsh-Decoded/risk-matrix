// The clients that the user may see, by code and name.
import { useQuery } from '@tanstack/react-query'
import { api } from './api'
import type { ClientNames } from './types'

export function useClientNames(isWanted = true) {
  return useQuery({ queryKey: ['client-names'], queryFn: () => api<ClientNames>('/api/client-names'), staleTime: 60_000, enabled: isWanted })
}
