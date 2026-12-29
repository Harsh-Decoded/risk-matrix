// A new user: user name, name, role and a first password, which the administrator tells the person.
import { useState, type FormEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Spinner } from '@/components/ui/spinner'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { useOpener } from '@/hooks/use-opener'
import type { RoleLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { addUser, useUsersChange } from './data'
import { NO_PASSWORD, PasswordFields, wrongPasswordBox } from './PasswordFields'

const FORM = 'new-user'

/** The role with the fewest rights comes last in the server's list; a new user starts with it. */
const firstRole = (roles: readonly RoleLine[]) => roles.at(-1)?.code ?? ''

export function NewUserDialog({ roles, onClose, onAdded }: { roles: readonly RoleLine[]; onClose: () => void; onAdded: (id: number, role: string) => void }) {
  const opener = useOpener(true)
  const [username, setUsername] = useState('')
  const [name, setName] = useState('')
  const [role, setRole] = useState(() => firstRole(roles))
  const [typed, setTyped] = useState(NO_PASSWORD)
  const [tried, setTried] = useState(false)
  const picked = roles.find((r) => r.code === role)
  const add = useUsersChange(addUser, ({ id }, user) => {
    toast.push({ tone: 'info', title: `${user.username} is added`, body: 'Give the person the user name and the password.' })
    onAdded(id, user.role)
  })

  const noUsername = tried && !username.trim()
  const noName = tried && !name.trim()
  const submit = (e: FormEvent) => {
    e.preventDefault()
    setTried(true)
    const wrong = !username.trim() ? `${FORM}-username` : !name.trim() ? `${FORM}-name` : wrongPasswordBox(FORM, typed)
    if (wrong) document.getElementById(wrong)?.focus()
    else if (!add.isPending) add.mutate({ username: username.trim(), display_name: name.trim(), role, password: typed.password })
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className="sm:max-w-md" finalFocus={opener}>
        <DialogHeader>
          <DialogTitle>New user</DialogTitle>
          <DialogDescription>Give the person the user name and the password yourself. The user name cannot be changed later.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <form id={FORM} onSubmit={submit} noValidate>
            <FieldGroup>
              <Field data-invalid={noUsername || undefined}>
                <FieldLabel htmlFor={`${FORM}-username`}>User name</FieldLabel>
                <Input
                  id={`${FORM}-username`}
                  autoFocus
                  autoComplete="off"
                  maxLength={32}
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  aria-invalid={noUsername || undefined}
                  aria-describedby={`${FORM}-username-hint`}
                  required
                />
                <FieldDescription id={`${FORM}-username-hint`}>3 to 32 letters, digits, dots, underlines or hyphens, starting with a letter</FieldDescription>
                {noUsername && <FieldError>Type a user name</FieldError>}
              </Field>
              <Field data-invalid={noName || undefined}>
                <FieldLabel htmlFor={`${FORM}-name`}>Name</FieldLabel>
                <Input id={`${FORM}-name`} autoComplete="off" maxLength={100} value={name} onChange={(e) => setName(e.target.value)} aria-invalid={noName || undefined} required />
                {noName && <FieldError>Type the name of the person</FieldError>}
              </Field>
              <Field>
                <FieldLabel htmlFor={`${FORM}-role`}>Role</FieldLabel>
                <SelectField id={`${FORM}-role`} value={role} onValueChange={setRole} options={roles.map((r) => ({ value: r.code, label: r.name }))} />
                <FieldDescription>{picked?.description}</FieldDescription>
              </Field>
              <PasswordFields id={FORM} value={typed} onChange={setTyped} tried={tried} />
              <ErrorState error={add.error} what="The user was not added" />
            </FieldGroup>
          </form>
        </DialogBody>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" form={FORM} disabled={add.isPending}>
            {add.isPending && <Spinner data-icon="inline-start" />}
            Add user
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
