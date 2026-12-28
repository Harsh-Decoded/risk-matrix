// The state of the system, asked again every few seconds while the page is open.
import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { Health } from '@/lib/server/types'

const EVERY_MS = 5_000

export function useHealth() {
  return useQuery({ queryKey: ['health'], queryFn: () => api<Health>('/api/health'), refetchInterval: EVERY_MS })
}
