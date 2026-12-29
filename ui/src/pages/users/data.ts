// What the page Users and roles asks and changes. After a change the list is asked again, and the clients of the user
// with it, so the table and the open sheet show what the server now has.
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import type { Added, Changed, ClientNames, ClientsOfUser, RoleLines, UserChange, UserLine, Users } from '@/lib/server/types'

const USERS = ['users'] as const

export function useUsers() {
  // a lock runs out by itself, so the list comes again now and then
  return useQuery({ queryKey: [...USERS, 'list'], queryFn: () => api<Users>('/api/users'), refetchInterval: 30_000 })
}

export function useRoles() {
  return useQuery({ queryKey: ['roles'], queryFn: () => api<RoleLines>('/api/roles'), staleTime: Infinity })
}

export function useClientsOfUser(id: number) {
  return useQuery({ queryKey: [...USERS, 'clients', id], queryFn: () => api<ClientsOfUser>(`/api/users/${id}/clients`) })
}

export function useClientNames() {
  return useQuery({ queryKey: ['client-names'], queryFn: () => api<ClientNames>('/api/client-names'), staleTime: 60_000 })
}

export type NewUser = { username: string; display_name: string; role: string; password: string }

export const addUser = (user: NewUser) => api<Added>('/api/users', { method: 'POST', json: user })

/** Sends the change number along, so two administrators cannot undo each other's work without noticing. */
export const changeUser = (user: UserLine, change: UserChange) =>
  api<Changed>(`/api/users/${user.id}`, { method: 'PUT', json: { version: user.version, change } })

/** A change of users. `onDone` runs once the new list is here. After a refusal the list comes again too: it may be old. */
export function useUsersChange<V, R>(run: (wanted: V) => Promise<R>, onDone: (result: R, wanted: V) => void) {
  const client = useQueryClient()
  const refresh = () => client.invalidateQueries({ queryKey: USERS })
  return useMutation({
    mutationFn: run,
    onSuccess: async (result, wanted) => {
      await refresh()
      onDone(result, wanted)
    },
    onError: refresh,
  })
}
