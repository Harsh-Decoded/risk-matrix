// One client. It has a PAN of its own or trades under a broker account, never both.
import { useState } from 'react'
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { SelectField, TextField } from '@/components/app/form'
import { faultOf, isOvertaken, toTheField } from '@/lib/server/change'
import type { AccountFields, ClientFields, ClientStatus } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { useClientChange } from './data'
import { asCode, panToSend, STATUS } from './rules'

const FORM = 'client'
const FIELDS = ['code', 'name', 'status', 'pan', 'broker_account', 'trade_ids']
const boxOf = (field: string) => `${FORM}-${field}`
const OPEN_OR_CLOSED = (['open', 'closed'] as const).map((value) => ({ value, label: STATUS[value].name }))

type Props = {
  /** null: a new client */
  was: ClientFields | null
  /** what the fields start with */
  start: ClientFields
  /** as the server has them now */
  clients: readonly ClientFields[]
  accounts: readonly AccountFields[]
  onClose: () => void
}

export function ClientDialog({ was, start, clients, accounts, onClose }: Props) {
  const [typed, setTyped] = useState<ClientFields>(() => ({ ...start, pan: '', status: start.status === 'closed' ? 'closed' : 'open' }))
  const save = useClientChange((now) => {
    toast.push({ tone: 'info', title: `${asCode(now.code)} is saved`, body: 'Positions and alerts follow within a few seconds.' })
    onClose()
  })
  const fault = (field: string) => faultOf(save.error, field)
  const change = (to: Partial<ClientFields>) => {
    setTyped((now) => ({ ...now, ...to }))
    if (Object.keys(to).some((field) => fault(field) !== null)) save.reset()
  }
  const isLate = was !== null && isOvertaken(save.error)
  const present = isLate ? (clients.find((c) => c.code === was.code) ?? null) : was
  const submit = () =>
    save.mutate({ was: present, now: { ...typed, pan: panToSend(typed.pan ?? '', present?.pan ?? null, typed.broker_account) } }, { onError: toTheField(FORM) })
  const accountChoices = [{ value: '', label: 'None, it has a PAN of its own' }, ...accounts.map((a) => ({ value: a.code, label: `${a.code} · ${a.name}` }))]

  return (
    <FormDialog
      id={FORM}
      className="sm:max-w-lg"
      title={was ? `Client ${was.code}` : 'New client'}
      description={was ? 'The code stays, because positions and limits go by it. A client is never removed, only closed.' : 'The code cannot be changed later.'}
      save={save}
      failed="The client was not saved"
      fields={FIELDS}
      overtaken={
        isLate && present
          ? {
              title: 'Somebody else changed this client in the meantime',
              text: `Now it is ${present.name}, ${STATUS[present.status].name.toLowerCase()}, ${present.broker_account ? `under ${present.broker_account}` : `PAN ${present.pan ?? 'missing'}`}, trade IDs ${present.trade_ids || 'none'}. Save again to put yours in its place.`,
            }
          : undefined
      }
      onSubmit={submit}
      onClose={onClose}
    >
      <div className="grid gap-4 sm:grid-cols-2">
        {!was && <TextField id={boxOf('code')} label="Code" fault={fault('code')} autoFocus={!start.code} value={typed.code} onChange={(e) => change({ code: e.target.value })} required />}
        <TextField id={boxOf('name')} label="Name" fault={fault('name')} autoFocus={Boolean(was ?? start.code)} value={typed.name} onChange={(e) => change({ name: e.target.value })} required />
        <Field data-invalid={fault('status') !== null || undefined}>
          <FieldLabel htmlFor={boxOf('status')}>Status</FieldLabel>
          <SelectField id={boxOf('status')} value={typed.status} options={OPEN_OR_CLOSED} onValueChange={(status) => change({ status: status as ClientStatus })} />
          <FieldDescription>A closed client that still trades or has positions raises an alert.</FieldDescription>
          {fault('status') && <FieldError>{fault('status')}</FieldError>}
        </Field>
        <Field data-invalid={fault('broker_account') !== null || undefined}>
          <FieldLabel htmlFor={boxOf('broker_account')}>Broker account</FieldLabel>
          <SelectField id={boxOf('broker_account')} value={typed.broker_account ?? ''} options={accountChoices} onValueChange={(code) => change({ broker_account: code || null })} />
          <FieldDescription>For a client that trades under the PAN of another broker.</FieldDescription>
          {fault('broker_account') && <FieldError>{fault('broker_account')}</FieldError>}
        </Field>
        {!typed.broker_account && (
          <TextField
            id={boxOf('pan')}
            label="PAN"
            hint={present?.pan ? `Its end is ${present.pan.replace('…', '')}. Leave the field empty to keep it.` : 'Five letters, four digits, one letter'}
            fault={fault('pan')}
            maxLength={10}
            value={typed.pan ?? ''}
            onChange={(e) => change({ pan: e.target.value })}
          />
        )}
      </div>
      <TextField
        id={boxOf('trade_ids')}
        label="Trade IDs"
        hint="What the order systems call the client, with a space between the IDs. MCX:C001 is an ID that is the client's on MCX only."
        fault={fault('trade_ids')}
        value={typed.trade_ids}
        onChange={(e) => change({ trade_ids: e.target.value })}
      />
    </FormDialog>
  )
}
