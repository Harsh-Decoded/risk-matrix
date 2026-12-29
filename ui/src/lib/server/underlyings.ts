// Everything that has futures or options now, for the lists that people pick from.
import { useQuery } from '@tanstack/react-query'
import { api } from './api'
import type { Underlyings } from './types'

export const useUnderlyings = () => useQuery({ queryKey: ['underlyings'], queryFn: () => api<Underlyings>('/api/underlyings'), staleTime: 60_000 })
