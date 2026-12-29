// The role: one of the fixed ones, each with what it is for. A change ends the user's sessions, so the new rights count
// from the next sign-in. Administrators cannot take their own role away: the last one could lock everybody out.
import { useState, type FormEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Field, FieldContent, FieldDescription, FieldError, FieldGroup, FieldLabel, FieldLegend, FieldSet, FieldTitle } from '@/components/ui/field'
import { RadioGroup, RadioGroupItem } from '@/components/ui/radio-group'
import { Spinner } from '@/components/ui/spinner'
import { ErrorState } from '@/components/app/states'
import type { RoleLine, UserLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { changeUser, useUsersChange } from './data'
import { seesAllClients } from './rules'

export function RoleTab({
  user,
  roles,
  isSelf,
  onSaved,
}: {
  user: UserLine
  roles: readonly RoleLine[]
  isSelf: boolean
  /** `needsClients`: the new role sees only given clients, and the user has none */
  onSaved: (needsClients: boolean) => void
}) {
  const [role, setRole] = useState(user.role)
  const save = useUsersChange(
    (wanted: string) => changeUser(user, { role: wanted }),
    (_, wanted) => {
      const name = roles.find((r) => r.code === wanted)?.name ?? wanted
      toast.push({ tone: 'info', title: `The role of ${user.username} is now ${name}`, body: 'The new rights count from the next sign-in.' })
      onSaved(!seesAllClients(wanted, roles) && user.clients === 0)
    },
  )
  const isChanged = role !== user.role
  const isOwn = isSelf && isChanged

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!isChanged || isOwn || save.isPending) return
    save.mutate(role)
    // Save is off until the next change, so the focus waits on the chosen role
    document.getElementById(`user-role-${role}`)?.focus()
  }

  return (
    <form onSubmit={submit}>
      <FieldGroup>
        <FieldSet>
          <FieldLegend variant="label">Role</FieldLegend>
          <FieldDescription>Saving signs the user out, so the new rights count at once.</FieldDescription>
          <RadioGroup value={role} onValueChange={(v) => setRole(String(v))}>
            {roles.map((r) => (
              <FieldLabel key={r.code} htmlFor={`user-role-${r.code}`}>
                <Field orientation="horizontal">
                  <RadioGroupItem value={r.code} id={`user-role-${r.code}`} />
                  <FieldContent>
                    <FieldTitle>{r.name}</FieldTitle>
                    <FieldDescription>{r.description}</FieldDescription>
                  </FieldContent>
                </Field>
              </FieldLabel>
            ))}
          </RadioGroup>
          {isOwn && <FieldError>You cannot change your own role. Another administrator can.</FieldError>}
        </FieldSet>
        <ErrorState error={save.error} what="The role was not saved" />
        <Field orientation="horizontal">
          <Button type="submit" disabled={!isChanged || isOwn || save.isPending}>
            {save.isPending && <Spinner data-icon="inline-start" />}
            Save
          </Button>
        </Field>
      </FieldGroup>
    </form>
  )
}
