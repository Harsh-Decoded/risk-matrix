// Picks the client that a trade ID belongs to. The client opens next with the ID added, and is saved there.
import { useMemo, useState } from 'react'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { ComboField } from '@/components/app/form'
import type { ClientFields } from '@/lib/server/types'

const FORM = 'owner'
const NOTHING_TO_SAVE = { isPending: false, error: null }

export function OwnerDialog({ id, clients, onPick, onClose }: { id: string; clients: readonly ClientFields[]; onPick: (client: ClientFields) => void; onClose: () => void }) {
  const [code, setCode] = useState('')
  const [tried, setTried] = useState(false)
  const choices = useMemo(() => clients.map((c) => ({ value: c.code, label: `${c.code} · ${c.name}` })), [clients])
  const submit = () => {
    setTried(true)
    const client = clients.find((c) => c.code === code)
    if (client) onPick(client)
    else document.getElementById(FORM)?.querySelector<HTMLElement>('input')?.focus()
  }
  return (
    <FormDialog
      id={FORM}
      title={`Whose is ${id}?`}
      description="Next the client opens with the ID added. Nothing is saved before you press Save there."
      save={NOTHING_TO_SAVE}
      failed="The client was not picked"
      action="Next"
      onSubmit={submit}
      onClose={onClose}
    >
      <Field data-invalid={(tried && !code) || undefined}>
        <FieldLabel>Client</FieldLabel>
        <ComboField aria-label="Client" value={code} options={choices} onValueChange={setCode} />
        {tried && !code && <FieldError>Pick a client</FieldError>}
      </Field>
    </FormDialog>
  )
}
