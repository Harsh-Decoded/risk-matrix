import { useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { CompanyActions } from '@/lib/server/types'

export const useCompanyActions = () => useQuery({ queryKey: ['company-actions'], queryFn: () => api<CompanyActions>('/api/company-actions'), refetchInterval: 60_000 })
