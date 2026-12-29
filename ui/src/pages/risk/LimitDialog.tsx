// One line of limits: whom it is for, and the limits. An empty box sets no limit. When somebody else changed the line in
// the meantime, the dialog says what is there now, and saving again puts these limits in its place.
import { useState } from 'react'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { AmountField, ComboField, SelectField } from '@/components/app/form'
import { faultOf, isOvertaken, toTheField } from '@/lib/server/change'
import type { ClientName, LimitFields } from '@/lib/server/types'
import { SEGMENTS } from '@/lib/server/words.gen'
import { toast } from '@/lib/toast'
import { useLimitChange } from './data'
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

  const submit = () => {
    setTried(true)
    if (hasNobody) document.getElementById(FORM)?.querySelector<HTMLElement>('input')?.focus()
    else save.mutate({ was: present, now: lineOf(draft) }, { onError: toTheField(FORM) })
  }

  const amount = (field: string, name: string, hint: string, autoFocus = false) => (
    <AmountField
      key={field}
      id={boxOf(field)}
      label={name}
      hint={hint}
      fault={faultOf(save.error, field)}
      autoFocus={autoFocus}
      value={draft.amounts[field] ?? ''}
      onChange={(e) => {
        change({ amounts: { ...draft.amounts, [field]: e.target.value } })
        if (faultOf(save.error, field) !== null) save.reset()
      }}
    />
  )

  return (
    <FormDialog
      id={FORM}
      className="sm:max-w-2xl"
      title={line ? `Limits of ${whomInWords(line)}` : 'New line of limits'}
      description="An empty box sets no limit here. More than the limit is a breach, and exactly the limit is none."
      save={save}
      failed="The limits were not saved"
      fields={['warn_percent', ...limits.map((l) => l.field)]}
      overtaken={
        isLate
          ? {
              title: `Somebody else ${present ? 'changed' : 'removed'} this line in the meantime`,
              text: `${present ? `It is now: ${limitsInWords(present)} ` : ''}Save again to put your limits in its place.`,
            }
          : undefined
      }
      onSubmit={submit}
      onClose={onClose}
    >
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
    </FormDialog>
  )
}
