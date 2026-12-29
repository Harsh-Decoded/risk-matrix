// One broker account: another broker, whose clients trade here under one PAN and count as one for the margin.
import { useState } from 'react'
import { Checkbox } from '@/components/ui/checkbox'
import { Field, FieldContent, FieldDescription, FieldLabel } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { TextField } from '@/components/app/form'
import { faultOf, isOvertaken, toTheField } from '@/lib/server/change'
import type { AccountFields } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { useAccountChange } from './data'
import { asCode, NEW_ACCOUNT, panToSend } from './rules'

const FORM = 'broker-account'
const FIELDS = ['code', 'name', 'pan']
const boxOf = (field: string) => `${FORM}-${field}`

/** Without `was` a new account; `accounts` as the server has them now. */
export function AccountDialog({ was, accounts, onClose }: { was: AccountFields | null; accounts: readonly AccountFields[]; onClose: () => void }) {
  const [typed, setTyped] = useState<AccountFields>(() => ({ ...(was ?? NEW_ACCOUNT), pan: '' }))
  const save = useAccountChange((now) => {
    toast.push({ tone: 'info', title: `${asCode(now.code)} is saved`, body: 'The margin follows within a few seconds.' })
    onClose()
  })
  const fault = (field: string) => faultOf(save.error, field)
  const change = (to: Partial<AccountFields>) => {
    setTyped((now) => ({ ...now, ...to }))
    if (Object.keys(to).some((field) => fault(field) !== null)) save.reset()
  }
  const isLate = was !== null && isOvertaken(save.error)
  const present = isLate ? (accounts.find((a) => a.code === was.code) ?? null) : was
  const submit = () => save.mutate({ was: present, now: { ...typed, pan: panToSend(typed.pan, present?.pan ?? null, null) ?? '' } }, { onError: toTheField(FORM) })

  return (
    <FormDialog
      id={FORM}
      title={was ? `Broker account ${was.code}` : 'New broker account'}
      description={was ? 'The code stays, because clients and limits go by it.' : 'The code cannot be changed later.'}
      save={save}
      failed="The broker account was not saved"
      fields={FIELDS}
      overtaken={
        isLate && present
          ? {
              title: 'Somebody else changed this account in the meantime',
              text: `Now it is ${present.name}, PAN ${present.pan}, ${present.cross_margin ? 'with' : 'without'} cross margin. Save again to put yours in its place.`,
            }
          : undefined
      }
      onSubmit={submit}
      onClose={onClose}
    >
      {!was && <TextField id={boxOf('code')} label="Code" fault={fault('code')} autoFocus value={typed.code} onChange={(e) => change({ code: e.target.value })} required />}
      <TextField id={boxOf('name')} label="Name" fault={fault('name')} autoFocus={was !== null} value={typed.name} onChange={(e) => change({ name: e.target.value })} required />
      <TextField
        id={boxOf('pan')}
        label="PAN"
        hint={present ? `Its end is ${present.pan.replace('…', '')}. Leave the field empty to keep it.` : 'Five letters, four digits, one letter'}
        fault={fault('pan')}
        maxLength={10}
        value={typed.pan}
        onChange={(e) => change({ pan: e.target.value })}
      />
      <Field orientation="horizontal">
        <Checkbox id={boxOf('cross_margin')} checked={typed.cross_margin} onCheckedChange={(on) => change({ cross_margin: on === true })} />
        <FieldContent>
          <FieldLabel htmlFor={boxOf('cross_margin')}>Cross margin</FieldLabel>
          <FieldDescription>The clearing corporation counts shares and futures of this account against each other.</FieldDescription>
        </FieldContent>
      </Field>
    </FormDialog>
  )
}
