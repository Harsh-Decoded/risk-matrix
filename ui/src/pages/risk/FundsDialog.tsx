// The ad hoc funds of one client for the day. They take the place of the amount in the list until somebody gives it back.
import { useState, type FormEvent } from 'react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Spinner } from '@/components/ui/spinner'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { useOpener } from '@/hooks/use-opener'
import { fmtDate } from '@/lib/format'
import type { ClientFunds } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { faultOf, isOvertaken, useFundsChange } from './data'
import { inRupees, plainAmount } from './rules'

const FORM = 'ad-hoc-funds'
const BOX = `${FORM}-amount`

/** `client` as the server has it now. */
export function FundsDialog({ client, day, onClose }: { client: ClientFunds; day: string; onClose: () => void }) {
  const opener = useOpener(true)
  const [seen] = useState(client.by_hand)
  const [typed, setTyped] = useState(client.ad_hoc ?? '')
  const [tried, setTried] = useState(false)
  const save = useFundsChange(({ now }) => {
    toast.push({ tone: 'info', title: now === null ? `The list counts again for ${client.code}` : `${client.code} has ${inRupees(now)} ad hoc funds today` })
    onClose()
  })
  const isLate = isOvertaken(save.error)
  const send = (now: string | null) => {
    if (!save.isPending) save.mutate({ client: client.code, day, was: isLate ? client.by_hand : seen, now }, { onError: () => document.getElementById(BOX)?.focus() })
  }
  const amount = plainAmount(typed)
  const fault = faultOf(save.error, 'ad_hoc') ?? (tried && amount === '' ? 'Type an amount. 0 adds nothing.' : null)
  const submit = (e: FormEvent) => {
    e.preventDefault()
    setTried(true)
    if (amount === '') document.getElementById(BOX)?.focus()
    else send(amount)
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className="sm:max-w-md" finalFocus={opener}>
        <DialogHeader>
          <DialogTitle>Ad hoc funds of {client.code}</DialogTitle>
          <DialogDescription>
            {client.name}. {client.ledger === null ? 'The list has no funds of this client' : `The ledger has ${inRupees(client.ledger)}`}. The amount counts for {fmtDate(day)} only.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <form id={FORM} onSubmit={submit} noValidate>
            <FieldGroup>
              <Field data-invalid={fault !== null || undefined}>
                <FieldLabel htmlFor={BOX}>Ad hoc funds in rupees</FieldLabel>
                <Input
                  id={BOX}
                  autoFocus
                  autoComplete="off"
                  inputMode="decimal"
                  className="text-right font-mono"
                  value={typed}
                  onChange={(e) => setTyped(e.target.value)}
                  aria-invalid={fault !== null || undefined}
                  aria-describedby={`${BOX}-hint`}
                />
                <FieldDescription id={`${BOX}-hint`}>{amount === '' || Number.isNaN(Number(amount)) ? 'What the broker adds to the ledger' : inRupees(amount)}</FieldDescription>
                {fault !== null && <FieldError>{fault}</FieldError>}
              </Field>
              {isLate ? (
                <WarningAlert>
                  <AlertTitle>Somebody else changed the funds in the meantime</AlertTitle>
                  <AlertDescription>
                    {client.by_hand === null ? 'Now the amount of the list counts.' : `Now ${inRupees(client.by_hand)} are set.`} Save again to put your amount in its place.
                  </AlertDescription>
                </WarningAlert>
              ) : (
                faultOf(save.error, 'ad_hoc') === null && <ErrorState error={save.error} what="The funds were not saved" />
              )}
            </FieldGroup>
          </form>
        </DialogBody>
        <DialogFooter>
          {client.by_hand !== null && (
            <Button variant="outline" className="sm:mr-auto" disabled={save.isPending} onClick={() => send(null)}>
              Use the list again
            </Button>
          )}
          <Button variant="outline" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" form={FORM} disabled={save.isPending}>
            {save.isPending && <Spinner data-icon="inline-start" />}
            Save
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
