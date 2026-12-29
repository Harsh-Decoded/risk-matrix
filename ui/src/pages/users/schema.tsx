// The columns of the page Users and roles, one row for each user.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { fmtTime } from '@/lib/format'
import type { RoleLine, UserLine } from '@/lib/server/types'
import { clientsShown, STATE_LABEL, STATE_TONE, userState } from './rules'

export function usersSchema(roles: readonly RoleLine[], now: number): GridColumn<UserLine>[] {
  return [
    { id: 'username', header: 'User', width: 140, value: (u) => u.username },
    { id: 'display_name', header: 'Name', width: 200, value: (u) => u.display_name },
    { id: 'role', header: 'Role', width: 130, value: (u) => u.role_name },
    {
      id: 'clients',
      header: 'Clients',
      kind: 'int',
      width: 90,
      summary: 'none',
      value: (u) => clientsShown(u, roles).value,
      render: (u) => {
        const { text, isEmpty } = clientsShown(u, roles)
        return isEmpty ? <StatusBadge tone="destructive">None</StatusBadge> : text
      },
    },
    { id: 'signed_in_at', header: 'Last sign-in', kind: 'date', width: 170, value: (u) => u.signed_in_at, render: (u) => (u.signed_in_at ? fmtTime(u.signed_in_at) : 'Never') },
    { id: 'sessions', header: 'Open sessions', kind: 'int', width: 110, summary: 'none', value: (u) => u.sessions },
    {
      id: 'state',
      header: 'State',
      width: 100,
      value: (u) => STATE_LABEL[userState(u, now)],
      render: (u) => {
        const state = userState(u, now)
        return <StatusBadge tone={STATE_TONE[state]}>{STATE_LABEL[state]}</StatusBadge>
      },
    },
  ]
}
