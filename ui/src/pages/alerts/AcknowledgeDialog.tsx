// Says that somebody has seen one or more alerts, with one comment for all of them.
import { useState, type FormEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Spinner } from '@/components/ui/spinner'
import { Textarea } from '@/components/ui/textarea'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { ErrorState } from '@/components/app/states'
import { useOpener } from '@/hooks/use-opener'
import type { DayAlert } from '@/lib/server/types'
import { useAcknowledge } from './data'
import { inAlerts, inClients, kindsOf } from './rules'

const FORM = 'acknowledge'

type Props = { day: string; alerts: readonly DayAlert[]; onClose: () => void; onDone: () => void }

export function AcknowledgeDialog({ day, alerts, onClose, onDone }: Props) {
  const opener = useOpener(true)
  const [comment, setComment] = useState('')
  const acknowledge = useAcknowledge(onDone)
  const [first, ...more] = alerts
  const kinds = kindsOf(alerts).map((k) => `${k.name}: ${inAlerts(k.count)} of ${inClients(k.clients)}`)
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!acknowledge.isPending) acknowledge.mutate({ day, numbers: alerts.map((a) => a.number), comment: comment.trim() })
  }
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className="sm:max-w-md" finalFocus={opener}>
        <DialogHeader>
          <DialogTitle>Acknowledge {inAlerts(alerts.length)}</DialogTitle>
          <DialogDescription>{first && more.length === 0 ? `${first.who}: ${first.message}` : `${kinds.join('. ')}.`}</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <form id={FORM} onSubmit={submit}>
            <FieldGroup>
              <Field>
                <FieldLabel htmlFor={`${FORM}-comment`}>Comment</FieldLabel>
                <Textarea id={`${FORM}-comment`} autoFocus value={comment} maxLength={1000} onChange={(e) => setComment(e.target.value)} aria-describedby={`${FORM}-hint`} />
                <FieldDescription id={`${FORM}-hint`}>It is kept with each alert and in the audit log. It may stay empty.</FieldDescription>
              </Field>
              <ErrorState error={acknowledge.error} what="Nothing was acknowledged" />
            </FieldGroup>
          </form>
        </DialogBody>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" form={FORM} disabled={acknowledge.isPending}>
            {acknowledge.isPending && <Spinner data-icon="inline-start" />}
            Acknowledge
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
