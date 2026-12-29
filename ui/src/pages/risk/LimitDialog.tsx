// One line of limits: whom it is for, and the limits. An empty box sets no limit. When somebody else changed the line in
// the meantime, the dialog says what is there now, and saving again puts these limits in its place.
import { useState, type FormEvent } from 'react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Spinner } from '@/components/ui/spinner'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { ComboField, SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { useOpener } from '@/hooks/use-opener'
import { ApiError } from '@/lib/server/api'
import type { ClientName, LimitFields } from '@/lib/server/types'
import { SEGMENTS } from '@/lib/server/words.gen'
import { toast } from '@/lib/toast'
import { faultOf, isOvertaken, useLimitChange } from './data'
import { amountInWords, draftOf, EVERY_SEGMENT, limitsFor, limitsInWords, lineKey, lineOf, NEW_LINE, SCOPES, whomInWords, type Draft, type Scope } from './rules'

const FORM = 'limit-line'
const boxOf = (field: string) => `${FORM}-${field}`

const SEGMENT_CHOICES = [{ value: '', label: EVERY_SEGMENT }, ...SEGMENTS.map((s) => ({ value: s.code, label: s.name }))]
const choicesOf = (names: readonly ClientName[]) => names.map((n) => ({ value: n.code, label: `${n.code} · ${n.name}` }))

type Props = {
  /** null: a new line */
  line: LimitFields | null
  /** as the server has them now */
  lines: readonly LimitFields[]
  clients: readonly ClientName[]
  accounts: readonly ClientName[]
  onClose: () => void
}

export function LimitDialog({ line, lines, clients, accounts, onClose }: Props) {
  const opener = useOpener(true)
  const [draft, setDraft] = useState<Draft>(() => (line ? draftOf(line) : NEW_LINE))
  const [tried, setTried] = useState(false)
  const save = useLimitChange(({ now }) => {
    toast.push({ tone: 'info', title: `The limits of ${whomInWords(now!)} are saved`, body: 'They count from the next check, within a second.' })
    onClose()
  })
  const change = (to: Partial<Draft>) => setDraft((now) => ({ ...now, ...to }))

  const isLate = line !== null && isOvertaken(save.error)
  const present = isLate ? (lines.find((l) => lineKey(l) === lineKey(line)) ?? null) : line
  const hasNobody = draft.scope !== 'everyone' && draft.code === ''
  const limits = limitsFor(draft.segment)
  const isKnownField = save.error instanceof ApiError && ['warn_percent', ...limits.map((l) => l.field)].includes(save.error.field ?? '')

  const submit = (e: FormEvent) => {
    e.preventDefault()
    setTried(true)
    if (hasNobody) document.getElementById(FORM)?.querySelector<HTMLElement>('input')?.focus()
    else if (!save.isPending)
      save.mutate(
        { was: present, now: lineOf(draft) },
        { onError: (error) => error instanceof ApiError && error.field && document.getElementById(boxOf(error.field))?.focus() },
      )
  }

  const amount = (field: string, name: string, hint: string, autoFocus = false) => {
    const fault = faultOf(save.error, field)
    return (
      <Field key={field} data-invalid={fault !== null || undefined}>
        <FieldLabel htmlFor={boxOf(field)}>{name}</FieldLabel>
        <Input
          id={boxOf(field)}
          autoFocus={autoFocus}
          autoComplete="off"
          inputMode="decimal"
          className="text-right font-mono"
          value={draft.amounts[field] ?? ''}
          onChange={(e) => {
            change({ amounts: { ...draft.amounts, [field]: e.target.value } })
            if (fault !== null) save.reset()
          }}
          aria-invalid={fault !== null || undefined}
          aria-describedby={`${boxOf(field)}-hint`}
        />
        <FieldDescription id={`${boxOf(field)}-hint`}>{hint}</FieldDescription>
        {fault !== null && <FieldError>{fault}</FieldError>}
      </Field>
    )
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className="sm:max-w-2xl" finalFocus={opener}>
        <DialogHeader>
          <DialogTitle>{line ? `Limits of ${whomInWords(line)}` : 'New line of limits'}</DialogTitle>
          <DialogDescription>An empty box sets no limit here. More than the limit is a breach, and exactly the limit is none.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <form id={FORM} onSubmit={submit} noValidate>
            <FieldGroup>
              {!line && (
                <div className="grid gap-4 sm:grid-cols-3">
                  <Field>
                    <FieldLabel htmlFor={boxOf('scope')}>For</FieldLabel>
                    <SelectField id={boxOf('scope')} value={draft.scope} options={SCOPES} onValueChange={(scope) => change({ scope: scope as Scope, code: '' })} />
                  </Field>
                  {draft.scope !== 'everyone' && (
                    <Field data-invalid={(tried && hasNobody) || undefined}>
                      <FieldLabel>{draft.scope === 'client' ? 'Client' : 'Broker account'}</FieldLabel>
                      <ComboField
                        key={draft.scope}
                        aria-label={draft.scope === 'client' ? 'Client' : 'Broker account'}
                        value={draft.code}
                        options={choicesOf(draft.scope === 'client' ? clients : accounts)}
                        onValueChange={(code) => change({ code })}
                      />
                      {tried && hasNobody && <FieldError>Pick one</FieldError>}
                    </Field>
                  )}
                  <Field>
                    <FieldLabel htmlFor={boxOf('segment')}>Segment</FieldLabel>
                    <SelectField id={boxOf('segment')} value={draft.segment} options={SEGMENT_CHOICES} onValueChange={(segment) => change({ segment })} />
                  </Field>
                </div>
              )}
              <div className="grid gap-4 sm:grid-cols-2">
                {limits.map((l, i) => amount(l.field, l.name, amountInWords(l, draft.amounts[l.field] ?? ''), line !== null && i === 0))}
                {amount('warn_percent', 'Warning from', '% of the limit. 0 gives no warnings.')}
              </div>
              {isLate ? (
                <WarningAlert>
                  <AlertTitle>Somebody else {present ? 'changed' : 'removed'} this line in the meantime</AlertTitle>
                  <AlertDescription>
                    {present && `It is now: ${limitsInWords(present)} `}
                    Save again to put your limits in its place.
                  </AlertDescription>
                </WarningAlert>
              ) : (
                !isKnownField && <ErrorState error={save.error} what="The limits were not saved" />
              )}
            </FieldGroup>
          </form>
        </DialogBody>
        <DialogFooter>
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
