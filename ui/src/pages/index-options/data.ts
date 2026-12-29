// What everybody holds in the options of each index, asked for again and again while the page shows it.
import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { IndexOptions } from '@/lib/server/types'

export const useIndexOptions = () => useQuery({ queryKey: ['index-options'], queryFn: () => api<IndexOptions>('/api/index-options'), refetchInterval: 2_000 })
