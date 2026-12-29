import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { Calendar } from '@/lib/server/types'

export const useCalendar = () => useQuery({ queryKey: ['calendar'], queryFn: () => api<Calendar>('/api/calendar'), staleTime: 60_000 })
