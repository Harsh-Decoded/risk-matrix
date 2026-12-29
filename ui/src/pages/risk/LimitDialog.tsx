// One line of limits: whom it is for, and the limits. An empty box sets no limit. When somebody else changed the line in
// the meantime, the dialog says what is there now, and saving again puts these limits in its place.
import { useState } from 'react'
import { Field, FieldLabel } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { AmountField, SelectField } from '@/components/app/form'
import { ScopeFields } from '@/components/app/ScopeFields'
import { hasNobody, overtakenBy } from '@/lib/deskLines'
import { faultOf, toTheField } from '@/lib/server/change'
import { presentLine, useLineChange } from '@/lib/server/deskLines'
import { SEGMENTS } from '@/lib/server/words.gen'
import { toast } from '@/lib/toast'
import type { LineDialogProps } from '@/workspace/DeskLinesTab'
import { amountInWords, draftOf, EVERY_SEGMENT, limitsFor, limitsInWords, lineKey, lineName, lineOf, NEW_LINE, type Draft } from './rules'

const FORM = 'limit-line'
const boxOf = (field: string) => `${FORM}-${field}`

const SEGMENT_CHOICES = [{ value: '', label: EVERY_SEGMENT }, ...SEGMENTS.map((s) => ({ value: s.code, label: s.name }))]

export function LimitDialog({ line, lines, onClose }: LineDialogProps) {
  const [draft, setDraft] = useState<Draft>(() => (line ? draftOf(line) : NEW_LINE))
  const [tried, setTried] = useState(false)
  const save = useLineChange('/api/limits', ({ now }) => {
    toast.push({ tone: 'info', title: `Saved ${lineName(now!)}`, body: 'The limits count from the next check, within a second.' })
    onClose()
  })
  const change = (to: Partial<Draft>) => setDraft((now) => ({ ...now, ...to }))
  const { isLate, present } = presentLine(save.error, line, lines, lineKey)
  const limits = limitsFor(draft.segment)

  const submit = () => {
    setTried(true)
    if (hasNobody(draft.whom)) document.getElementById(FORM)?.querySelector<HTMLElement>('input')?.focus()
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
      title={line ? `Change ${lineName(line)}` : 'New line of limits'}
      description="An empty box sets no limit here. More than the limit is a breach, and exactly the limit is none."
      save={save}
      failed="The limits were not saved"
      fields={['warn_percent', ...limits.map((l) => l.field)]}
      overtaken={isLate ? overtakenBy(present, 'line', limitsInWords) : undefined}
      onSubmit={submit}
      onClose={onClose}
    >
      {!line && (
        <div className="grid gap-4 sm:grid-cols-3">
          <ScopeFields form={FORM} whom={draft.whom} tried={tried} onChange={(whom) => change({ whom })} />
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
