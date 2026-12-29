// The ad hoc funds of one client for the day. They take the place of the amount in the list until somebody gives it back.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { FormDialog } from '@/components/app/FormDialog'
import { AmountField } from '@/components/app/form'
import { plainAmount } from '@/lib/deskLines'
import { fmtDate } from '@/lib/format'
import { faultOf, isOvertaken } from '@/lib/server/change'
import type { ClientFunds } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { useFundsChange } from './data'
import { inRupees } from './rules'

const FORM = 'ad-hoc-funds'
const BOX = `${FORM}-ad_hoc`

/** `client` as the server has it now. */
export function FundsDialog({ client, day, onClose }: { client: ClientFunds; day: string; onClose: () => void }) {
  const [seen] = useState(client.by_hand)
  const [typed, setTyped] = useState(client.ad_hoc ?? '')
  const [tried, setTried] = useState(false)
  const save = useFundsChange(({ now }) => {
    toast.push({ tone: 'info', title: now === null ? `The list counts again for ${client.code}` : `${client.code} has ${inRupees(now)} ad hoc funds today` })
    onClose()
  })
  const toBox = () => document.getElementById(BOX)?.focus()
  const send = (now: string | null) =>
    save.mutate({ client: client.code, day, was: isOvertaken(save.error) ? client.by_hand : seen, now }, { onError: toBox })
  const amount = plainAmount(typed)
  const submit = () => {
    setTried(true)
    if (amount === '') toBox()
    else send(amount)
  }

  return (
    <FormDialog
      id={FORM}
      title={`Ad hoc funds of ${client.code}`}
      description={
        <>
          {client.name}. {client.ledger === null ? 'The list has no funds of this client' : `The ledger has ${inRupees(client.ledger)}`}. The amount counts for {fmtDate(day)} only.
        </>
      }
      save={save}
      failed="The funds were not saved"
      fields={['ad_hoc']}
      overtaken={{
        title: 'Somebody else changed the funds in the meantime',
        text: `${client.by_hand === null ? 'Now the amount of the list counts.' : `Now ${inRupees(client.by_hand)} are set.`} Save again to put your amount in its place.`,
      }}
      extra={
        client.by_hand !== null && (
          <Button variant="outline" className="sm:mr-auto" disabled={save.isPending} onClick={() => send(null)}>
            Use the list again
          </Button>
        )
      }
      onSubmit={submit}
      onClose={onClose}
    >
      <AmountField
        id={BOX}
        label="Ad hoc funds in rupees"
        hint={amount === '' || Number.isNaN(Number(amount)) ? 'What the broker adds to the ledger' : inRupees(amount)}
        fault={faultOf(save.error, 'ad_hoc') ?? (tried && amount === '' ? 'Type an amount. 0 adds nothing.' : null)}
        autoFocus
        value={typed}
        onChange={(e) => setTyped(e.target.value)}
      />
    </FormDialog>
  )
}
