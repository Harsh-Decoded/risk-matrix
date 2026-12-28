// Users and roles: who can sign in, with which role, and which clients a trader sees. Enter or a double click opens a
// user. After adding a trader the client codes open at once, because a trader without clients sees nothing.
import { useCallback, useMemo, useState } from 'react'
import { PencilIcon, PlusIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ErrorState } from '@/components/app/states'
import { DataGrid } from '@/grid/DataGrid'
import { useUser } from '@/lib/server/session'
import type { RoleLine, UserLine } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useRoles, useUsers } from './data'
import { NewUserDialog } from './NewUserDialog'
import { seesAllClients } from './rules'
import { usersSchema } from './schema'
import { UserSheet, type SheetTab } from './UserSheet'

const NO_USERS: UserLine[] = []
const NO_ROLES: RoleLine[] = []
const rowKey = (u: UserLine) => String(u.id)

export function UsersPage() {
  const me = useUser()?.id
  const users = useUsers()
  const roles = useRoles()
  const roleLines = roles.data ?? NO_ROLES
  const rows = users.data?.users ?? NO_USERS
  // the time of the list decides whether a lock still holds
  const schema = useMemo(() => usersSchema(roleLines, users.dataUpdatedAt), [roleLines, users.dataUpdatedAt])
  const [open, setOpen] = useState<{ id: number; tab: SheetTab } | null>(null)
  const [adding, setAdding] = useState(false)
  const shown = rows.find((u) => u.id === open?.id) ?? null
  const edit = useCallback((u: UserLine) => setOpen({ id: u.id, tab: 'profile' }), [])
  const rowMenu = useCallback((u: UserLine) => [{ label: 'Edit user', icon: PencilIcon, onSelect: () => edit(u) }], [edit])

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">Users and roles</h1>
      <PageToolbar>
        <Button variant="ghost" size="sm" disabled={!roles.data} onClick={() => setAdding(true)}>
          <PlusIcon data-icon="inline-start" />
          New user
        </Button>
      </PageToolbar>
      <ErrorState error={roles.error} what="The roles are missing" onRetry={() => void roles.refetch()} />
      <ErrorState error={users.error} what="The users are missing" onRetry={() => void users.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="users"
          label="Users"
          schema={schema}
          data={rows}
          rowKey={rowKey}
          loading={users.isPending}
          defaultDensity="normal"
          footer={false}
          onRowClick={edit}
          rowMenu={rowMenu}
          empty="No users yet"
        />
      </div>
      <UserSheet
        user={shown}
        roles={roleLines}
        tab={open?.tab ?? 'profile'}
        onTab={(tab) => setOpen((now) => now && { ...now, tab })}
        onClose={() => setOpen(null)}
        isSelf={shown?.id === me}
      />
      {adding && (
        <NewUserDialog
          roles={roleLines}
          onClose={() => setAdding(false)}
          onAdded={(id, role) => {
            setAdding(false)
            if (!seesAllClients(role, roleLines)) setOpen({ id, tab: 'codes' })
          }}
        />
      )}
    </div>
  )
}
