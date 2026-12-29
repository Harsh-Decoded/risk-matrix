// Set a password: the administrator types the new one twice and tells the user. It also unlocks the user and ends every
// session, so nobody goes on with the old one.
import { useState, type FormEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { FieldGroup } from '@/components/ui/field'
import { Spinner } from '@/components/ui/spinner'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { ErrorState } from '@/components/app/states'
import { useOpener } from '@/hooks/use-opener'
import type { UserLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { changeUser, useUsersChange } from './data'
import { NO_PASSWORD, PasswordFields, wrongPasswordBox } from './PasswordFields'

const FORM = 'set-password'

export function PasswordDialog({ user, onClose }: { user: UserLine; onClose: () => void }) {
  const opener = useOpener(true)
  const [typed, setTyped] = useState(NO_PASSWORD)
  const [tried, setTried] = useState(false)
  const save = useUsersChange(
    (password: string) => changeUser(user, { password }),
    () => {
      toast.push({ tone: 'info', title: `The password of ${user.username} is set`, body: 'Tell the user. Their sessions have ended.' })
      onClose()
    },
  )
  const submit = (e: FormEvent) => {
    e.preventDefault()
    setTried(true)
    const wrong = wrongPasswordBox(FORM, typed)
    if (wrong) document.getElementById(wrong)?.focus()
    else if (!save.isPending) save.mutate(typed.password)
  }
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className="sm:max-w-md" finalFocus={opener}>
        <DialogHeader>
          <DialogTitle>Set the password of {user.username}</DialogTitle>
          <DialogDescription>Tell the user the new password yourself. Saving also unlocks the user and signs them out.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <form id={FORM} onSubmit={submit} noValidate>
            <FieldGroup>
              <PasswordFields id={FORM} value={typed} onChange={setTyped} tried={tried} />
              <ErrorState error={save.error} what="The password was not set" />
            </FieldGroup>
          </form>
        </DialogBody>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" form={FORM} disabled={save.isPending}>
            {save.isPending && <Spinner data-icon="inline-start" />}
            Set password
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
