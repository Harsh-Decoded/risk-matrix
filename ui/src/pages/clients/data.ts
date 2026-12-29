// The client list as the server has it, and its changes. Every change says what the person saw, so nobody undoes the work
// of somebody else without noticing.
import { useMutation, useQuery } from '@tanstack/react-query'
import { api } from '@/lib/server/api'
import { useChange } from '@/lib/server/change'
import { CLIENTS } from '@/lib/server/clients'
import type { AccountFields, ClientFields, ClientList, ListResult, UnknownTraders } from '@/lib/server/types'

/** The names of the two lists on the server. */
export type ListName = 'clients' | 'broker-accounts'

export const useClientList = () => useQuery({ queryKey: [...CLIENTS, 'list'], queryFn: () => api<ClientList>('/api/clients') })
export const useUnknownTraders = () => useQuery({ queryKey: [...CLIENTS, 'unknown'], queryFn: () => api<UnknownTraders>('/api/clients/unknown'), refetchInterval: 10_000 })

/** Without `was` the line is new. */
type Change<F> = { was: F | null; now: F }
const changeIn = <F,>(list: ListName) => (change: Change<F>) => api(`/api/${list}`, { method: 'PUT', json: change })
export const useClientChange = (onDone: (now: ClientFields) => void) => useChange(CLIENTS, changeIn<ClientFields>('clients'), (_, change) => onDone(change.now))
export const useAccountChange = (onDone: (now: AccountFields) => void) => useChange(CLIENTS, changeIn<AccountFields>('broker-accounts'), (_, change) => onDone(change.now))

const sendList = (list: ListName, isTrial: boolean) => (text: string) => api<ListResult>(`/api/${list}/list`, { method: 'POST', json: { text, is_trial: isTrial } })
/** What the list would change. Nothing is stored. */
export const useListTrial = (list: ListName) => useMutation({ mutationFn: sendList(list, true) })
export const useListLoad = (list: ListName, onDone: (result: ListResult) => void) => useChange(CLIENTS, sendList(list, false), onDone)
