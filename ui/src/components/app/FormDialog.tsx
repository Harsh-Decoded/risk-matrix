// A dialog with a form in it: Enter saves, Esc leaves. A refusal stands below the fields, unless it is about one of them.
import type { FormEvent, ReactNode } from 'react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { FieldGroup } from '@/components/ui/field'
import { Spinner } from '@/components/ui/spinner'
import { useOpener } from '@/hooks/use-opener'
import { ApiError } from '@/lib/server/api'
import { isOvertaken } from '@/lib/server/change'
import { DialogBody, DialogFrame } from './DialogFrame'
import { ErrorState } from './states'
import { WarningAlert } from './surfaces'

type Props = {
  /** also the beginning of the ids of its fields */
  id: string
  title: string
  description: ReactNode
  save: { isPending: boolean; error: unknown }
  /** what the refusal means: "The limits were not saved" */
  failed: string
  /** the names of the fields that show what is wrong with them */
  fields?: readonly string[]
  /** what stands there now, after somebody else was faster; saving again overwrites it */
  overtaken?: { title: string; text: ReactNode }
  action?: string
  /** whether there is something to save */
  isReady?: boolean
  /** a button on the left */
  extra?: ReactNode
  /** the width */
  className?: string
  onSubmit: () => void
  onClose: () => void
  children: ReactNode
}

export function FormDialog({ id, title, description, save, failed, fields = [], overtaken, action = 'Save', isReady = true, extra, className = 'sm:max-w-md', onSubmit, onClose, children }: Props) {
  const opener = useOpener(true)
  const isAtField = save.error instanceof ApiError && fields.includes(save.error.field ?? '')
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (isReady && !save.isPending) onSubmit()
  }
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className={className} finalFocus={opener}>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <form id={id} onSubmit={submit} noValidate>
            <FieldGroup>
              {children}
              {overtaken && isOvertaken(save.error) ? (
                <WarningAlert>
                  <AlertTitle>{overtaken.title}</AlertTitle>
                  <AlertDescription>{overtaken.text}</AlertDescription>
                </WarningAlert>
              ) : (
                !isAtField && <ErrorState error={save.error} what={failed} />
              )}
            </FieldGroup>
          </form>
        </DialogBody>
        <DialogFooter>
          {extra}
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" form={id} disabled={!isReady || save.isPending}>
            {save.isPending && <Spinner data-icon="inline-start" />}
            {action}
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
