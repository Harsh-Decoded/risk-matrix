// The name of the person. The user name stays as it was made, because the audit log names people by it.
import { useState, type FormEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Spinner } from '@/components/ui/spinner'
import { ErrorState } from '@/components/app/states'
import type { UserLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { changeUser, useUsersChange } from './data'

const NAME = 'user-profile-name'

export function ProfileTab({ user }: { user: UserLine }) {
  const [name, setName] = useState(user.display_name)
  const [tried, setTried] = useState(false)
  const save = useUsersChange(
    (display_name: string) => changeUser(user, { display_name }),
    () => toast.push({ tone: 'info', title: `The name of ${user.username} is saved` }),
  )
  const isMissing = tried && !name.trim()
  const isChanged = name.trim() !== user.display_name

  const submit = (e: FormEvent) => {
    e.preventDefault()
    setTried(true)
    // Save is off until the next change, so the focus waits in the box
    document.getElementById(NAME)?.focus()
    if (name.trim() && isChanged && !save.isPending) save.mutate(name.trim())
  }

  return (
    <form onSubmit={submit} noValidate>
      <FieldGroup>
        <Field>
          <FieldLabel htmlFor="user-profile-username">User name</FieldLabel>
          <Input id="user-profile-username" value={user.username} readOnly aria-describedby="user-profile-username-hint" />
          <FieldDescription id="user-profile-username-hint">The user signs in with it. It cannot be changed.</FieldDescription>
        </Field>
        <Field data-invalid={isMissing || undefined}>
          <FieldLabel htmlFor={NAME}>Name</FieldLabel>
          <Input id={NAME} autoComplete="off" maxLength={100} value={name} onChange={(e) => setName(e.target.value)} aria-invalid={isMissing || undefined} required />
          {isMissing && <FieldError>Type the name of the person</FieldError>}
        </Field>
        <ErrorState error={save.error} what="The name was not saved" />
        <Field orientation="horizontal">
          <Button type="submit" disabled={!isChanged || save.isPending}>
            {save.isPending && <Spinner data-icon="inline-start" />}
            Save
          </Button>
        </Field>
      </FieldGroup>
    </form>
  )
}
