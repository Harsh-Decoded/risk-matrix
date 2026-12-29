// The entries of the audit log, newest first and a thousand at a time, filtered by the server; and what it can be
// filtered by.
import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { AuditChoices, AuditEntries } from '@/lib/server/types'
import { dayRange } from './rules'

export type AuditFilter = { user: string; action: string; from: string; to: string }

export function useAuditEntries(f: AuditFilter) {
  return useInfiniteQuery({
    queryKey: ['audit', 'entries', f],
    initialPageParam: null as number | null,
    queryFn: ({ pageParam }) => {
      const p = new URLSearchParams(dayRange(f.from, f.to))
      if (f.user) p.set('user', f.user)
      if (f.action) p.set('action', f.action)
      if (pageParam !== null) p.set('before_id', String(pageParam))
      return api<AuditEntries>(`/api/audit?${p}`)
    },
    getNextPageParam: (last) => (last.has_more ? (last.entries.at(-1)?.id ?? null) : null),
  })
}

export const useAuditChoices = () => useQuery({ queryKey: ['audit', 'choices'], queryFn: () => api<AuditChoices>('/api/audit/choices') })
