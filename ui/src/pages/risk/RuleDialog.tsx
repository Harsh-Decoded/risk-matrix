// One rule of the desk: what is looked at, when it is worth an alert, how bad that is, and for whom.
import { useMemo, useState } from 'react'
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { choicesOf, ComboField, ManyField, SelectField, TextField } from '@/components/app/form'
import { overtakenBy } from '@/lib/deskLines'
import { faultOf, toTheField } from '@/lib/server/change'
import { useBrokerAccountNames, useClientNames } from '@/lib/server/clients'
import { presentLine, useLineChange } from '@/lib/server/deskLines'
import { useUnderlyings } from '@/lib/server/underlyings'
import { toast } from '@/lib/toast'
import type { LineDialogProps } from '@/workspace/DeskLinesTab'
import { conditionInWords, draftOf, FIGURE_CHOICES, figureOf, ruleInWords, ruleKey, ruleName, ruleOf, type Draft } from './ruleLines'

const FORM = 'desk-rule'
const boxOf = (field: keyof Draft) => `${FORM}-${field}`
const FIELDS = ['name', 'figure', 'condition', 'severity', 'clients', 'broker_accounts', 'underlyings', 'message']
const SEVERITIES = [
  { value: 'warning', label: 'Warning' },
  { value: 'breach', label: 'Breach' },
]

export function RuleDialog({ line, lines, onClose }: LineDialogProps) {
  const [draft, setDraft] = useState<Draft>(() => draftOf(line ?? {}))
  const clients = useClientNames().data?.clients
  const accounts = useBrokerAccountNames().data?.accounts
  const underlyings = useUnderlyings().data?.underlyings
  const choices = useMemo(
    () => ({ clients: choicesOf(clients), accounts: choicesOf(accounts), underlyings: (underlyings ?? []).map((u) => ({ value: u.symbol, label: u.symbol })) }),
    [clients, accounts, underlyings],
  )
  const save = useLineChange('/api/rules', ({ now }) => {
    toast.push({ tone: 'info', title: `Saved ${ruleName(now!)}`, body: 'It counts from the next check, within a second.' })
    onClose()
  })
  const { isLate, present } = presentLine(save.error, line, lines, ruleKey)
  const faultAt = (field: keyof Draft) => faultOf(save.error, field)
  const change = (to: Partial<Draft>) => {
    setDraft((now) => ({ ...now, ...to }))
    if (Object.keys(to).some((field) => faultAt(field as keyof Draft) !== null)) save.reset()
  }
  const figure = figureOf(draft.figure)

  return (
    <FormDialog
      id={FORM}
      className="sm:max-w-2xl"
      title={line ? `Change ${ruleName(line)}` : 'New rule'}
      description="As long as the figure of a client fulfils the condition, there is an alert."
      save={save}
      failed="The rule was not saved"
      fields={FIELDS}
      overtaken={isLate ? overtakenBy(present, 'rule', ruleInWords) : undefined}
      onSubmit={() => save.mutate({ was: present, now: ruleOf(draft) }, { onError: toTheField(FORM) })}
      onClose={onClose}
    >
      <div className="grid gap-4 sm:grid-cols-2">
        <TextField id={boxOf('name')} label="Name" hint="Stands in the alert" fault={faultAt('name')} autoFocus value={draft.name} onChange={(e) => change({ name: e.target.value })} />
        <Field>
          <FieldLabel htmlFor={boxOf('severity')}>Severity</FieldLabel>
          <SelectField id={boxOf('severity')} value={draft.severity} options={SEVERITIES} onValueChange={(severity) => change({ severity })} />
        </Field>
        <Field data-invalid={faultAt('figure') !== null || undefined}>
          <FieldLabel htmlFor={boxOf('figure')}>Figure</FieldLabel>
          <ComboField id={boxOf('figure')} placeholder="Type a part of its name" value={draft.figure} options={FIGURE_CHOICES} onValueChange={(code) => change({ figure: code })} />
          {figure && <FieldDescription>{figure.meaning}</FieldDescription>}
          {faultAt('figure') && <FieldError>{faultAt('figure')}</FieldError>}
        </Field>
        <TextField
          id={boxOf('condition')}
          label="Condition"
          hint={conditionInWords(draft.figure, draft.condition)}
          fault={faultAt('condition')}
          className="font-mono"
          value={draft.condition}
          onChange={(e) => change({ condition: e.target.value })}
        />
        <ManyField id={boxOf('clients')} label="Clients" hint="With no client and no broker account, for everyone" fault={faultAt('clients')} values={draft.clients} options={choices.clients} onChange={(codes) => change({ clients: codes })} />
        <ManyField id={boxOf('broker_accounts')} label="Broker accounts" hint="All clients of these accounts" fault={faultAt('broker_accounts')} values={draft.broker_accounts} options={choices.accounts} onChange={(codes) => change({ broker_accounts: codes })} />
        <ManyField
          id={boxOf('underlyings')}
          label="Underlyings"
          hint={figure?.isOfUnderlyings ? 'Without any, all of them' : 'Only for a figure in one underlying or one contract'}
          fault={faultAt('underlyings')}
          disabled={!figure?.isOfUnderlyings}
          values={figure?.isOfUnderlyings ? draft.underlyings : []}
          options={choices.underlyings}
          onChange={(symbols) => change({ underlyings: symbols })}
        />
        <TextField id={boxOf('message')} label="Message" hint="Stands at the end of the alert, such as what to do" fault={faultAt('message')} value={draft.message} onChange={(e) => change({ message: e.target.value })} />
      </div>
    </FormDialog>
  )
}
