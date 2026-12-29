// One line of limits on index options: whom and which index it is for, and the limits in crore. An empty box leaves the
// limit to the next line, and in the end to the exchanges.
import { useState } from 'react'
import { Field, FieldLabel } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { AmountField, ComboField } from '@/components/app/form'
import { ScopeFields } from '@/components/app/ScopeFields'
import { hasNobody, overtakenBy } from '@/lib/deskLines'
import { faultOf, toTheField } from '@/lib/server/change'
import { presentLine, useLineChange } from '@/lib/server/deskLines'
import { useUnderlyings } from '@/lib/server/underlyings'
import { INDEX_LIMITS } from '@/lib/server/words.gen'
import { toast } from '@/lib/toast'
import type { LineDialogProps } from '@/workspace/DeskLinesTab'
import { amountInWords, draftOf, limitsInWords, lineKey, lineName, lineOf, NEW_LINE, type Draft } from './rules'

const FORM = 'index-limit-line'

export function LimitDialog({ line, lines, onClose }: LineDialogProps) {
  const [draft, setDraft] = useState<Draft>(() => (line ? draftOf(line) : NEW_LINE))
  const [tried, setTried] = useState(false)
  const underlyings = useUnderlyings().data?.underlyings ?? []
  const save = useLineChange('/api/index-limits', ({ now }) => {
    toast.push({ tone: 'info', title: `Saved ${lineName(now!)}`, body: 'The limits count from the next check, within a second.' })
    onClose()
  })
  const change = (to: Partial<Draft>) => setDraft((now) => ({ ...now, ...to }))
  const { isLate, present } = presentLine(save.error, line, lines, lineKey)

  const submit = () => {
    setTried(true)
    if (hasNobody(draft.whom)) document.getElementById(FORM)?.querySelector<HTMLElement>('input')?.focus()
    else save.mutate({ was: present, now: lineOf(draft) }, { onError: toTheField(FORM) })
  }

  return (
    <FormDialog
      id={FORM}
      className="sm:max-w-2xl"
      title={line ? `Change ${lineName(line)}` : 'New line of limits on index options'}
      description="The limits can only be lower than those of the exchanges. For an empty box the next line counts, and otherwise the exchanges' limit."
      save={save}
      failed="The limits were not saved"
      fields={INDEX_LIMITS.map((l) => l.field)}
      overtaken={isLate ? overtakenBy(present, 'line', limitsInWords) : undefined}
      onSubmit={submit}
      onClose={onClose}
    >
      {!line && (
        <div className="grid gap-4 sm:grid-cols-3">
          <ScopeFields form={FORM} whom={draft.whom} tried={tried} onChange={(whom) => change({ whom })} />
          <Field>
            <FieldLabel>Index</FieldLabel>
            <ComboField
              aria-label="Index"
              placeholder="Every index"
              value={draft.index}
              options={underlyings.filter((u) => u.kind === 'index').map((u) => ({ value: u.symbol, label: u.symbol }))}
              onValueChange={(index) => change({ index })}
            />
          </Field>
        </div>
      )}
      <div className="grid gap-4 sm:grid-cols-2">
        {INDEX_LIMITS.map(({ field, name, most }, i) => (
          <AmountField
            key={field}
            id={`${FORM}-${field}`}
            label={name}
            hint={amountInWords(most, draft.amounts[field] ?? '')}
            fault={faultOf(save.error, field)}
            autoFocus={line !== null && i === 0}
            value={draft.amounts[field] ?? ''}
            onChange={(e) => {
              change({ amounts: { ...draft.amounts, [field]: e.target.value } })
              if (faultOf(save.error, field) !== null) save.reset()
            }}
          />
        ))}
      </div>
    </FormDialog>
  )
}
