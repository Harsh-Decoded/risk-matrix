// The columns that say whom a line of the desk is for.
import { useMemo } from 'react'
import type { GridColumn } from '@/grid/core/gridColumn'
import { whomOf, type Scope } from '@/lib/deskLines'
import { useBrokerAccountNames, useClientNames } from '@/lib/server/clients'
import type { ClientName, DeskLine } from '@/lib/server/types'

const FOR: Record<Scope, string> = { client: 'Client', broker_account: 'Broker account', everyone: 'Every client' }

/** The name of the client or broker account that a line is for. */
export type NameOf = (line: DeskLine) => string | null

const byCode = (names: readonly ClientName[] | undefined) => new Map((names ?? []).map((n) => [n.code, n.name]))

export function useNameOf(): NameOf {
  const clients = useClientNames().data?.clients
  const accounts = useBrokerAccountNames().data?.accounts
  return useMemo(() => {
    const [client, account] = [byCode(clients), byCode(accounts)]
    return (line) => client.get(line.client ?? '') ?? account.get(line.broker_account ?? '') ?? null
  }, [clients, accounts])
}

export const whomColumns = (nameOf: NameOf): GridColumn<DeskLine>[] => [
  { id: 'for', header: 'For', width: 120, value: (l) => FOR[whomOf(l).scope] },
  { id: 'code', header: 'Code', width: 100, value: (l) => whomOf(l).code || null },
  { id: 'name', header: 'Name', width: 180, value: nameOf },
]
