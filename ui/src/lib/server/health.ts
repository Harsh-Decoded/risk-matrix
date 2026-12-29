// The state of the system, asked again every few seconds while something shows it.
import { useQuery } from '@tanstack/react-query'
import { api } from './api'
import type { Health } from './types'

const EVERY_MS = 5_000

export const useHealth = (enabled = true) => useQuery({ queryKey: ['health'], queryFn: () => api<Health>('/api/health'), refetchInterval: EVERY_MS, enabled })
